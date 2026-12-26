// スキルの手順に書く、資料への参照（DEC-20261226-task-orchestration）。本文は写さず、ID だけを書く。Rust 側は domain/skill_ref.rs。
import { tr } from "../../../shared/i18n";

/** 手順に入れる文。いつ読むかは、前後の文章で書く */
export function refText(k: { id: string; title: string }): string {
  return tr(`「${k.title}」（yoke-ref:${k.id}）を読む`, `Read “${k.title}” (yoke-ref:${k.id})`);
}

/** 選択範囲を文に置き換える。戻り値は新しい本文と、入れた文の直後の位置 */
export function insertAt(text: string, start: number, end: number, add: string): { text: string; caret: number } {
  const from = Math.max(0, Math.min(start, text.length));
  const to = Math.max(from, Math.min(end, text.length));
  return { text: text.slice(0, from) + add + text.slice(to), caret: from + add.length };
}
