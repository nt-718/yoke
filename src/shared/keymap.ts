// エディタ風のキーボード操作（DEC-20261126-editor-style-controls）。VS Code のクイックオープン／コマンドパレット・サイドバー、
// vim の NORMAL モード風の一覧移動（j/k・gg/G・g系の画面移動・/・:）を定義する。ここは純粋な判定だけを置く。
import { tr } from "./i18n";

/** キー入力の受け先。INSERT＝文字入力欄、TERMINAL＝端末（xterm）。NORMAL のときだけ1文字のショートカットを解釈する。 */
export type FocusMode = "NORMAL" | "INSERT" | "TERMINAL";

export interface FocusLike {
  tagName: string;
  type?: string;
  isContentEditable?: boolean;
  closest?: (selector: string) => unknown;
}

const TEXT_INPUT_TYPES = new Set(["", "text", "search", "number", "date", "email", "url", "password", "tel"]);

export function focusModeOf(el: FocusLike | null | undefined): FocusMode {
  if (!el) return "NORMAL";
  if (el.closest?.(".xterm")) return "TERMINAL";
  const tag = el.tagName.toUpperCase();
  if (tag === "TEXTAREA" || tag === "SELECT" || el.isContentEditable) return "INSERT";
  if (tag === "INPUT") return TEXT_INPUT_TYPES.has((el.type ?? "").toLowerCase()) ? "INSERT" : "NORMAL";
  return "NORMAL";
}

/** g に続けて押すキー → 画面（vim の g 系の移動） */
export const GO_KEYS: Record<string, string> = {
  d: "dashboard",
  w: "workspace",
  p: "projects",
  u: "usage",
  r: "knowledge",
  s: "skills",
  t: "tools",
  m: "memory",
  b: "playbooks",
  f: "profiles",
  a: "automations",
  ",": "settings",
};

export type NormalAction =
  | { type: "move"; delta: 1 | -1 }
  | { type: "edge"; to: "first" | "last" }
  | { type: "open" }
  | { type: "go"; screen: string }
  | { type: "search" }
  | { type: "command" }
  | { type: "help" }
  | { type: "hints" }
  | { type: "pending" }
  | { type: "none" };

/** NORMAL モードの1キーを解釈する。pending は前のキー（"g" の2打鍵目待ち）。 */
export function normalKey(key: string, pending: string | null): { action: NormalAction; pending: string | null } {
  if (pending === "g") {
    if (key === "g") return { action: { type: "edge", to: "first" }, pending: null };
    const screen = GO_KEYS[key];
    return { action: screen ? { type: "go", screen } : { type: "none" }, pending: null };
  }
  switch (key) {
    case "j":
    case "ArrowDown":
      return { action: { type: "move", delta: 1 }, pending: null };
    case "k":
    case "ArrowUp":
      return { action: { type: "move", delta: -1 }, pending: null };
    case "G":
      return { action: { type: "edge", to: "last" }, pending: null };
    case "g":
      return { action: { type: "pending" }, pending: "g" };
    case "Enter":
    case "o":
    case "l":
      return { action: { type: "open" }, pending: null };
    case "/":
      return { action: { type: "search" }, pending: null };
    case ":":
      return { action: { type: "command" }, pending: null };
    case "?":
      return { action: { type: "help" }, pending: null };
    case "f":
      return { action: { type: "hints" }, pending: null };
    default:
      return { action: { type: "none" }, pending: null };
  }
}

export interface FuzzyResult {
  score: number;
  /** 一致した文字の位置（UTF-16の添字、昇順） */
  indices: number[];
}

const BOUNDARY = /[\s\-_/.:・、，,（(「[]/;

function matchTerm(term: string, text: string): FuzzyResult | null {
  const at = text.indexOf(term);
  if (at >= 0) {
    const indices = Array.from({ length: term.length }, (_, i) => at + i);
    let score = 100 + term.length * 10 - Math.min(at, 50);
    if (at === 0 || BOUNDARY.test(text[at - 1])) score += 30;
    return { score, indices };
  }
  // 部分列（fzf風）：連続・語頭の一致を高く、散らばりを低く評価する
  const indices: number[] = [];
  let pos = 0;
  let prev = -2;
  let score = 0;
  for (const ch of term) {
    const i = text.indexOf(ch, pos);
    if (i < 0) return null;
    for (let k = 0; k < ch.length; k++) indices.push(i + k);
    score += i === prev + 1 ? 8 : 1;
    if (i === 0 || BOUNDARY.test(text[i - 1])) score += 5;
    prev = i + ch.length - 1;
    pos = i + ch.length;
  }
  score -= (indices[indices.length - 1] - indices[0]) * 0.5;
  return { score, indices };
}

/** fzf風のあいまい一致。空白で区切った語がすべて（順不同で）一致したときだけ結果を返す。大文字小文字は区別しない。 */
export function fuzzyMatch(query: string, text: string): FuzzyResult | null {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (terms.length === 0) return { score: 0, indices: [] };
  const t = text.toLowerCase();
  let score = 0;
  const all = new Set<number>();
  for (const term of terms) {
    const m = matchTerm(term, t);
    if (!m) return null;
    score += m.score;
    m.indices.forEach((i) => all.add(i));
  }
  return { score, indices: [...all].sort((a, b) => a - b) };
}

/** 一致位置で文字列を区切る（強調表示用）。 */
export function splitByIndices(text: string, indices: number[]): { text: string; hit: boolean }[] {
  const set = new Set(indices);
  const out: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const hit = set.has(i);
    const last = out[out.length - 1];
    if (last && last.hit === hit) last.text += text[i];
    else out.push({ text: text[i], hit });
  }
  return out;
}

export interface KeyHelpGroup {
  group: string;
  items: { keys: string; label: string }[];
}

/** キー一覧（? で表示）。ネイティブメニューのショートカット（⌘T・⇧⌘T・⌘D・⌘W・⌘J 等）もここに載せる。 */
export const keyHelp = (): KeyHelpGroup[] => [
  {
    group: tr("全体", "General"),
    items: [
      { keys: tr("⌘P ／ ⌘K", "⌘P / ⌘K"), label: tr("クイックオープン（★・最近開いたものが上。文字を入れるとファイルも）", "Quick open (★ and recent items first; type to include files)") },
      { keys: tr("⌘⇧P ／ : ／ F1", "⌘⇧P / : / F1"), label: tr("コマンドパレット", "Command palette") },
      { keys: "⌘N", label: tr("新しい作業", "New work") },
      { keys: "⌘B", label: tr("サイドメニュー", "Side menu") },
      { keys: "⇧⌘I", label: tr("アシスタント", "Assistant") },
      { keys: tr("f ／ ⌘L", "f / ⌘L"), label: tr("ヒント（画面の項目を記号で押す）", "Hints (press an on-screen item by its letters)") },
      { keys: tr("記号を ⇧ ／ ⌥ で", "Letters with ⇧ / ⌥"), label: tr("⌘クリック（新しいタブ）／右クリックのメニュー", "⌘-click (new tab) / right-click menu") },
      { keys: tr("⌥⌘[ ／ ⌥⌘]", "⌥⌘[ / ⌥⌘]"), label: tr("ページの前／次のタブ（タブの上では ← →）", "Previous / next tab in the page (← → on a tab)") },
      { keys: "⌘0", label: tr("サイドメニューへ移動", "Focus side menu") },
      { keys: tr("⌘[ ／ ⌘]", "⌘[ / ⌘]"), label: tr("戻る／進む", "Back / forward") },
      { keys: tr("⌃⌘1〜8", "⌃⌘1–8"), label: tr("画面", "Screen") },
      { keys: "⌘,", label: tr("設定", "Settings") },
      { keys: "?", label: tr("キー一覧", "Keyboard shortcuts") },
    ],
  },
  {
    group: tr("一覧", "Lists"),
    items: [
      { keys: tr("j ／ k ／ ↓ ↑", "j / k / ↓ ↑"), label: tr("次／前", "Next / previous") },
      { keys: tr("gg ／ G", "gg / G"), label: tr("先頭／末尾", "First / last") },
      { keys: tr("Enter ／ o ／ l", "Enter / o / l"), label: tr("開く", "Open") },
      { keys: "/", label: tr("検索", "Search") },
      { keys: "Esc", label: tr("入力欄から抜ける", "Leave the input field") },
      { keys: tr("g d ／ g w ／ g p ／ g u", "g d / g w / g p / g u"), label: tr("ダッシュボード／ワークスペース／プロジェクト／使用量", "Dashboard / Workspace / Projects / Usage") },
      { keys: tr("g r ／ g s ／ g t ／ g m ／ g f ／ g a ／ g ,", "g r / g s / g t / g m / g f / g a / g ,"), label: tr("ルール／スキル／ツール／メモリ／エージェント／自動化／設定", "Rules / Skills / Tools / Memory / Agents / Automations / Settings") },
    ],
  },
  {
    group: tr("ワークスペース", "Workspace"),
    items: [
      { keys: "⌘T", label: tr("新しいタブ", "New tab") },
      { keys: tr("⌘D ／ ⇧⌘D", "⌘D / ⇧⌘D"), label: tr("右に分割／下に分割", "Split right / split down") },
      { keys: "⌘W", label: tr("ペインを閉じる", "Close pane") },
      { keys: "⇧⌘T", label: tr("閉じたタブ・ペインを開き直す", "Reopen closed tab or pane") },
      { keys: tr("⌘1〜9", "⌘1–9"), label: tr("タブ（9は最後）", "Tab (9 is the last)") },
      { keys: tr("⌃Tab ／ ⌃⇧Tab ／ ⇧⌘] ⇧⌘[", "⌃Tab / ⌃⇧Tab / ⇧⌘] ⇧⌘["), label: tr("次／前のタブ", "Next / previous tab") },
      { keys: "⌥⌘← → ↑ ↓", label: tr("隣のペインへ", "Adjacent pane") },
      { keys: "⇧⌘↩", label: tr("ペインの最大化／戻す", "Maximize / restore pane") },
      { keys: tr("境目で ← → ↑ ↓ ／ Home", "On a divider: ← → ↑ ↓ / Home"), label: tr("ペインの大きさ／均等", "Resize panes / even out") },
      { keys: "⌘F", label: tr("検索（チャット・端末）", "Find (chat, terminal)") },
      { keys: "⌘J", label: tr("次の対応待ち", "Next needing attention") },
      { keys: "⌥⌘T", label: tr("シェル", "Shell") },
      { keys: "⌥⌘E", label: tr("エディタ", "Editor") },
      { keys: "⌃`", label: tr("チャット／端末", "Chat / terminal") },
    ],
  },
  {
    group: tr("チャットの入力欄", "Chat input"),
    items: [
      { keys: tr("Enter ／ ⇧Enter", "Enter / ⇧Enter"), label: tr("送る／改行", "Send / new line") },
      { keys: "↑ / ↓", label: tr("前に送った指示を呼び戻す／新しいほうへ戻る（空の欄か文の先頭で）", "Bring back earlier instructions / go back to newer (in an empty box or at the start of the text)") },
      { keys: "/", label: tr("コマンドの候補（先頭で）", "Command suggestions (at the start)") },
      { keys: "@", label: tr("サブエージェントの候補（Claude Code）", "Subagent suggestions (Claude Code)") },
      { keys: tr("↑ ↓ ／ Tab ／ Esc", "↑ ↓ / Tab / Esc"), label: tr("候補を選ぶ／入れる／閉じる", "Select / insert / close a suggestion") },
      { keys: "⌘V", label: tr("画像・ファイルを貼り付けて添付", "Paste images or files to attach") },
    ],
  },
  {
    group: tr("パレット", "Palette"),
    items: [
      { keys: tr("↑ ↓ ／ ⌃N ⌃P ／ ⌃J ⌃K", "↑ ↓ / ⌃N ⌃P / ⌃J ⌃K"), label: tr("候補を選ぶ", "Select an item") },
      { keys: tr("Enter ／ ⌘Enter", "Enter / ⌘Enter"), label: tr("開く／右に分割（ファイルは新しいタブ）", "Open / split right (files: new tab)") },
      { keys: tr(": ／ >", ": / >"), label: tr("コマンド", "Commands") },
      { keys: "Esc", label: tr("閉じる", "Close") },
    ],
  },
];
