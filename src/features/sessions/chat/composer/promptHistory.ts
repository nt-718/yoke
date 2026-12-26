// チャットの入力欄で ↑↓ を押して、前に送った指示を呼び戻す（DEC-20261224-input-history）。純粋関数。
// 元にするのは、会話ログの依頼と、この画面から送った文（ログに載る前・コメントを添えた文のため。アプリの実行中だけ）。
// 呼び戻すのは書いた文だけ：送るときに足した添付の指名・画面の文脈の行は外す。

import { stripContextLine } from "../../../assistant/context";
import { splitAttachmentMentions } from "./attachments";

/** 会話ログの項目のうち、履歴に使う部分 */
export interface LogItem {
  kind: string;
  ts: string | null;
  text: string | null;
  /** スラッシュコマンドを呼んだ行（text が打った行） */
  cmd?: string;
}

/** この画面から送った文。text は入力欄に書いた文、full は実際に送った文 */
export interface SentPrompt {
  text: string;
  full: string;
  at: number;
}

/** 呼び戻している途中の状態。entries は始めたときの履歴（古い順）、draft は書きかけだった文 */
export interface Recall {
  entries: string[];
  index: number;
  draft: string;
}

const SENT_LIMIT = 100;
/** 会話ログの1項目の上限（Rust の transcript.rs › MAX_TEXT）。超えた文は末尾が省略されているので使わない */
const LOG_TEXT_MAX = 40_000;
/** Claude Code が圧縮のあとに依頼として書く引き継ぎ文。人の指示ではない */
const COMPACT_SUMMARY = "This session is being continued from a previous conversation";

const typed = (s: string) => stripContextLine(splitAttachmentMentions(s.trim()).rest).trim();
/** 会話ログと送った文を突き合わせるときの形（空白・改行の違いを無視する） */
const keyOf = (s: string) => typed(s).replace(/\s+/g, " ");

/** 送った文を足す（多くなったら古いものから捨てる） */
export function addSent(list: SentPrompt[], p: SentPrompt): SentPrompt[] {
  return [...list, p].slice(-SENT_LIMIT);
}

/** 呼び戻せる指示（古い順）。同じ文は新しいほうだけを残す */
export function promptHistory(items: LogItem[], sent: SentPrompt[]): string[] {
  const own = new Set(sent.map((s) => keyOf(s.full)));
  const all: { text: string; at: number }[] = [];
  let last = 0;
  for (const it of items) {
    const at = it.ts ? Date.parse(it.ts) : NaN;
    // 時刻のない項目は、直前の項目と同じ時刻とみなす
    if (!Number.isNaN(at)) last = at;
    if (!it.text || !(it.kind === "user" || it.cmd)) continue;
    if (it.text.length > LOG_TEXT_MAX && Array.from(it.text).length > LOG_TEXT_MAX) continue;
    if (it.text.startsWith(COMPACT_SUMMARY) || own.has(keyOf(it.text))) continue;
    all.push({ text: typed(it.text), at: last });
  }
  for (const s of sent) all.push({ text: s.text.trim(), at: s.at });
  all.sort((a, b) => a.at - b.at);
  const seen = new Set<string>();
  const out: string[] = [];
  for (const { text } of all.reverse()) {
    if (!text || seen.has(text)) continue;
    seen.add(text);
    out.push(text);
  }
  return out.reverse();
}

/** 呼び戻した文のまま（書き換えていない）なら、その状態。書き換えたら null */
export function activeRecall(r: Recall | null | undefined, text: string): Recall | null {
  return r && r.entries[r.index] === text ? r : null;
}

/**
 * ↑↓ を履歴に使うか。使わなければ、ふつうのカーソルの移動に任せる。
 * ↑ は、カーソルが文の先頭（空の欄も）のとき。呼び戻した直後（カーソルが末尾）は、↑↓ で続けてたどれる。
 */
export function recallDirection(e: { key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }, text: string, selStart: number, selEnd: number, recalling: boolean): "older" | "newer" | null {
  if (e.shiftKey || e.ctrlKey || e.metaKey || e.altKey || selStart !== selEnd) return null;
  const atEnd = recalling && selStart === text.length;
  if (e.key === "ArrowUp") return selStart === 0 || atEnd ? "older" : null;
  if (e.key === "ArrowDown") return atEnd ? "newer" : null;
  return null;
}

/** 1つ動かす。recall が null なら履歴を抜けて書きかけに戻る。動けなければ null（これより古いものがない） */
export function stepRecall(r: Recall | null, dir: "older" | "newer", text: string, history: () => string[]): { text: string; recall: Recall | null } | null {
  if (!r) {
    if (dir === "newer") return null;
    // 今の欄と同じ文は飛ばす（押しても変わらないように見えるため）
    const entries = history().filter((x) => x !== text);
    if (entries.length === 0) return null;
    const index = entries.length - 1;
    return { text: entries[index], recall: { entries, index, draft: text } };
  }
  const index = r.index + (dir === "older" ? -1 : 1);
  if (index < 0) return null;
  if (index >= r.entries.length) return { text: r.draft, recall: null };
  return { text: r.entries[index], recall: { ...r, index } };
}
