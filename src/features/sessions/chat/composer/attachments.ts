// チャットの入力欄の画像（DEC-20261128-chat-image-input）とファイル（DEC-20261205-chat-file-attachments）の添付。純粋関数。
// 保存・形式の判定はyoke（Rust）が行う。ここでは画面で受け取ったファイルの選別と、渡すためのbase64変換だけ。
import { plural, tr } from "../../../../shared/i18n";

export const IMAGE_MAX_BYTES = 20 * 1024 * 1024;
/** 1回に添付できる数（画像とファイルを合わせて） */
export const IMAGES_PER_MESSAGE = 10;
/** 画像のほかに添付できるファイル（Claude Code のみ。中身は Rust 側でも確かめる） */
export const FILE_EXTS = ["csv", "tsv", "txt", "md", "json", "yaml", "yml", "xml", "log", "pdf"];

export interface Attachment {
  /** 保存が終わるまでは仮のID（tmp-…） */
  id: string;
  name: string;
  bytes: number;
  mediaType: string | null;
  /** 縮小表示（貼り付け・ドロップはブラウザのobject URL、ファイル選択はyokeが返すdata URL） */
  preview: string | null;
  pending: boolean;
  /** file：画像以外のファイル（送るときは @"<パス>" で指名する。DEC-20261205-chat-file-attachments） */
  kind?: "image" | "file";
}

const isImage = (type: string) => /^image\/(png|jpeg|gif|webp)$/.test(type);
export const extOf = (name: string) => (name.includes(".") ? name.slice(name.lastIndexOf(".") + 1).toLowerCase() : "");

/**
 * 受け取ったファイルを、添付できるものと、できないもの（理由つき）に分ける。数の上限もここで見る。
 * files：画像以外のファイルも受け付けるか（Claude Code のセッション）。
 */
export function splitFiles<T extends { name: string; type: string; size: number }>(
  list: T[],
  already: number,
  files = false,
): { accept: T[]; reject: { name: string; reason: string }[] } {
  const accept: T[] = [];
  const reject: { name: string; reason: string }[] = [];
  for (const f of list) {
    const ok = isImage(f.type) || (files && FILE_EXTS.includes(extOf(f.name)));
    if (!ok)
      reject.push({
        name: f.name || tr("ファイル", "File"),
        reason: files
          ? tr("添付できるのは画像と、CSV・TSV・テキスト・Markdown・JSON・YAML・XML・ログ・PDF です", "You can attach images and CSV, TSV, text, Markdown, JSON, YAML, XML, log or PDF files")
          : tr("PNG・JPEG・GIF・WebP の画像だけ添付できます", "Only PNG, JPEG, GIF, and WebP images can be attached"),
      });
    else if (f.size > IMAGE_MAX_BYTES) reject.push({ name: f.name, reason: tr("大きすぎます（20MBまで）", "Too large (up to 20 MB)") });
    else if (already + accept.length >= IMAGES_PER_MESSAGE) reject.push({ name: f.name, reason: tr(`添付は1回に${IMAGES_PER_MESSAGE}個までです`, `Up to ${plural(IMAGES_PER_MESSAGE, "attachment")} per message`) });
    else accept.push(f);
  }
  return { accept, reject };
}

/** 縮小表示の代わりに出す短い種類名（CSV・PDF など） */
export function kindLabel(a: Pick<Attachment, "name" | "kind">): string {
  if (a.kind !== "file") return tr("画像", "Image");
  return extOf(a.name).toUpperCase() || tr("ファイル", "File");
}

const ATTACHMENT_MENTION = /^@"([^"]*\/attachments\/[^"/]+\/att_[0-9a-f]{32}\/([^"/]+))"[ \t]*/;

/**
 * 送った依頼の先頭の、yoke の添付フォルダを指す `@"<パス>"`（DEC-20261205-chat-file-attachments）をファイル名に分ける。
 * チャットの表示で長いパスの代わりに名前を出すため。ほかの `@"…"` はそのまま残す。
 */
export function splitAttachmentMentions(text: string): { files: string[]; rest: string } {
  const files: string[] = [];
  let rest = text;
  for (let m = ATTACHMENT_MENTION.exec(rest); m; m = ATTACHMENT_MENTION.exec(rest)) {
    files.push(m[2]);
    rest = rest.slice(m[0].length);
  }
  return { files, rest };
}

/** バイト列をbase64にする（大きな画像でも引数の上限を超えないよう分けて変換する）。 */
export function bytesToBase64(b: Uint8Array): string {
  let s = "";
  const step = 0x8000;
  for (let i = 0; i < b.length; i += step) s += String.fromCharCode(...b.subarray(i, i + step));
  return btoa(s);
}

export function formatSize(n: number): string {
  if (n < 1024) return `${n}B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)}KB`;
  return `${(n / 1024 / 1024).toFixed(1)}MB`;
}

/** 送信できるか：添付の保存中は送らない。本文・画像・コメント（DEC-20261204-markdown-comments。comments は件数）のどれかが要る。 */
export function canSend(text: string, atts: Attachment[], comments = 0): boolean {
  if (atts.some((a) => a.pending)) return false;
  return text.trim().length > 0 || atts.length > 0 || comments > 0;
}

/** 本文の先頭に1行を添える（スラッシュコマンド・空の本文には添えない。DEC-20261128-assistant-and-proposals） */
export function withPrefix(prefix: string | null, text: string): string {
  if (!prefix || text.trim() === "" || text.trimStart().startsWith("/")) return text;
  return `${prefix}\n${text}`;
}
