// 端末の ⌥（DEC-20261201-terminal-option-as-meta）。設定「⌥ をメタキーにする」がオンのとき、⌥＋キーを Esc＋キーとして送る（xterm の macOptionIsMeta）。純粋関数。

interface KeyLike {
  type: string;
  code: string;
  key: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}

/**
 * メタにせず、文字のまま送るキー。JISキーボードの ⌥¥ は「\」を打つ唯一の手段なので残す。
 * 送る文字を返す（当てはまらなければ null）。USキーボードにはこのキーがない。
 */
export function literalOptionKey(ev: KeyLike, optionAsMeta: boolean): string | null {
  if (!optionAsMeta || ev.type !== "keydown" || ev.code !== "IntlYen") return null;
  if (!ev.altKey || ev.ctrlKey || ev.metaKey || ev.shiftKey || ev.key.length !== 1) return null;
  return ev.key;
}
