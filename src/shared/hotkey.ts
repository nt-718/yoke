// どこからでも yoke を呼ぶキー（DEC-20261201-global-hotkey）。保存の形は `Ctrl+Alt+Shift+Cmd+<KeyboardEvent.code>`。使えるかどうかは本体が判定する。

interface KeyLike {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

const MODIFIER = /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$|^(CapsLock|Fn|FnLock)$/;

/** 押されたキーを保存の形にする。修飾キーだけ（まだ組み合わせの途中）なら null */
export function accelerator(e: KeyLike): string | null {
  if (!e.code || MODIFIER.test(e.code)) return null;
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Cmd", e.code].filter(Boolean).join("+");
}

const SYMBOL: Record<string, string> = { Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Cmd: "⌘" };
const KEY: Record<string, string> = { Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/" };

/** 画面の表示（⌥Space など）。空なら空 */
export function hotkeyLabel(s: string): string {
  if (!s) return "";
  return s
    .split("+")
    .map((p) => SYMBOL[p] ?? KEY[p] ?? p.replace(/^(Key|Digit)(?=.$)/, ""))
    .join("");
}

/**
 * 呼ばれたときの行き先。
 * waiting：承認待ち・入力待ちのrun（古い順）。focused：ワークスペースで見ているrun。front：押したとき yoke が前面にあったか。
 * 移る先があれば移り、なければ、前面にあったときは隠す。見ているものしか待っていないときも隠す。
 */
export function hotkeyAction(waiting: string[], focused: string | null, front: boolean): { go: string } | "stay" | "hide" {
  const at = focused ? waiting.indexOf(focused) : -1;
  // 呼び出したとき、待っているものを既に見ているなら、そのまま見せる
  if (!front && at >= 0) return "stay";
  const next = at >= 0 ? waiting[(at + 1) % waiting.length] : waiting[0];
  if (next && next !== focused) return { go: next };
  return front ? "hide" : "stay";
}
