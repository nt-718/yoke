// チャットの入力欄の「次の指示の候補」。候補の生成はyoke（Rust）が行う（prompt_suggestion_get）。
// ここでは、いつ見せるか・Tabで何を入れるかだけを決める（純粋関数）。

export interface Suggestion {
  text: string | null;
  turnKey?: string;
}

/** 入力欄に薄く見せる候補。入力が空で、添付がなく、承認・入力待ちでないときだけ。 */
export function visibleSuggestion(s: Suggestion | null, text: string, attachments: number, blocked: boolean): string | null {
  const t = s?.text?.trim();
  if (!t) return null;
  if (blocked || attachments > 0 || text !== "") return null;
  return t;
}

/** Tabで候補を入力欄へ入れる条件（⇧Tab・修飾キー付き・変換中は除く）。入れるだけで、送信は人が行う。 */
export function acceptsSuggestion(e: { key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }, shown: string | null): boolean {
  return shown !== null && e.key === "Tab" && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey;
}
