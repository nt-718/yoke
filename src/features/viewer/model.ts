// ファイル表示（DEC-20261129-file-viewers）の純粋な処理：種類の判定・パスの解決・文字コード・CSVの読み取り。
// 中身は信頼しない表示データ。Markdown等をHTMLとして解釈しない。HTMLファイルはスクリプトを動かさずに描く（DEC-20261129-safe-html-view）。
import { labels, tr } from "../../shared/i18n";

export type FileKind = "markdown" | "csv" | "pdf" | "image" | "html" | "text";
export const KIND_LABEL: Record<FileKind, string> = labels(() => ({ markdown: "Markdown", csv: "CSV", pdf: "PDF", image: tr("画像", "Image"), html: "HTML", text: tr("テキスト", "Text") }));

const EXT: Record<string, FileKind> = {
  md: "markdown",
  markdown: "markdown",
  mdx: "markdown",
  csv: "csv",
  tsv: "csv",
  pdf: "pdf",
  png: "image",
  jpg: "image",
  jpeg: "image",
  gif: "image",
  webp: "image",
  svg: "image",
  html: "html",
  htm: "html",
};

/** 表示する種類。整えて表示する種類でなければ、文字のファイルとして表示する（DEC-20261129-view-text-files。文字でなければRust側が断る） */
export function fileKindOf(path: string): FileKind {
  return viewKindOf(path) ?? "text";
}

/** 文字のファイルの行（末尾の改行は行に数えない） */
export function textLines(text: string): string[] {
  const lines = text.split(/\r\n|\r|\n/);
  if (lines.length > 1 && lines[lines.length - 1] === "") lines.pop();
  return lines;
}

/** 整えて表示する種類（Rust側 domain/file_view.rs と同じ。最終的な判定はRust側） */
export function viewKindOf(path: string): FileKind | null {
  const name = path.split("/").pop() ?? "";
  const dot = name.lastIndexOf(".");
  return dot > 0 ? (EXT[name.slice(dot + 1).toLowerCase()] ?? null) : null;
}

/** 文字として読む種類（原文の表示・エディタでの編集ができる） */
export function isTextKind(kind: FileKind | null): boolean {
  return kind === "markdown" || kind === "csv" || kind === "html" || kind === "text";
}

/**
 * HTMLの表示に付けるCSP（DEC-20261129-safe-html-view）。sandbox の iframe と、アプリのCSPに重ねる。
 * スクリプト・外部への接続・フォームの送信・入れ子の枠はすべて止め、文書の中の style と data: の画像・フォントだけ許す。
 */
export const HTML_PREVIEW_CSP = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; media-src data:; form-action 'none'; base-uri 'none'";

/** HTMLの中の画像・リンクの参照先の分類。file は作業フォルダ内のパス */
export type HtmlRef = { kind: "file"; path: string } | { kind: "anchor" } | { kind: "data" } | { kind: "external" };
export function classifyHtmlRef(fromFile: string, ref: string): HtmlRef {
  const r = ref.trim();
  if (r === "" || r.startsWith("#")) return { kind: "anchor" };
  if (/^data:/i.test(r)) return { kind: "data" };
  const path = resolveRelative(fromFile, r);
  return path ? { kind: "file", path } : { kind: "external" };
}

export function baseName(path: string): string {
  return path.split("/").pop() || path;
}

/** 文書の中の相対リンクを、作業フォルダからの相対パスにする。外へ出るもの・URL・絶対パスは null */
export function resolveRelative(fromFile: string, href: string): string | null {
  const clean = href.split("#")[0].split("?")[0];
  if (!clean || clean.startsWith("/") || clean.startsWith("~") || /^[a-z][a-z0-9+.-]*:/i.test(clean)) return null;
  const parts = fromFile.split("/").slice(0, -1);
  for (const seg of clean.split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") {
      if (parts.length === 0) return null;
      parts.pop();
    } else parts.push(seg);
  }
  return parts.length ? parts.join("/") : null;
}

/** 見出しの文字から、GitHub風のアンカー名を作る */
export function headingSlug(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .replace(/\s/g, "-");
}

export function bytesOf(base64: string): Uint8Array<ArrayBuffer> {
  const bin = atob(base64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/** 文字コードを判定して文字にする：BOM → UTF-8として正しければUTF-8 → Shift_JIS（日本語のExcelのCSV） */
export function decodeText(bytes: Uint8Array): { text: string; encoding: string } {
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return { text: new TextDecoder("utf-16le").decode(bytes), encoding: "UTF-16" };
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return { text: new TextDecoder("utf-16be").decode(bytes), encoding: "UTF-16" };
  try {
    return { text: new TextDecoder("utf-8", { fatal: true }).decode(bytes), encoding: "UTF-8" };
  } catch {
    try {
      return { text: new TextDecoder("shift_jis", { fatal: true }).decode(bytes), encoding: "Shift_JIS" };
    } catch {
      // どちらでもない。読めない文字は � になる（読めたことにしない）
      return { text: new TextDecoder("utf-8").decode(bytes), encoding: tr("不明（読めない文字があります）", "unknown (some characters are unreadable)") };
    }
  }
}

export interface Table {
  rows: string[][];
  cols: number;
  /** 行・列の上限で途中までにしたか */
  truncated: boolean;
  /** 引用符が閉じていない（壊れている可能性） */
  unclosed: boolean;
}
export const MAX_ROWS = 100_000;
export const MAX_COLS = 200;

/** 区切り文字。.tsv はタブ。それ以外は、先頭の数行で引用符の外に出る回数が最も多いもの */
export function detectDelimiter(path: string, text: string): string {
  if (/\.tsv$/i.test(path)) return "\t";
  const counts: Record<string, number> = { ",": 0, "\t": 0, ";": 0 };
  let quoted = false;
  let lines = 0;
  for (let i = 0; i < text.length && i < 20_000 && lines < 5; i++) {
    const c = text[i];
    if (c === '"') quoted = !quoted;
    else if (!quoted && c === "\n") lines++;
    else if (!quoted && c in counts) counts[c]++;
  }
  return Object.entries(counts).reduce((a, b) => (b[1] > a[1] ? b : a), [",", counts[","]] as [string, number])[0];
}

/** RFC 4180 風（引用符の中の改行・区切り・"" に対応）。空の行は捨てる */
export function parseTable(text: string, delimiter: string, maxRows = MAX_ROWS, maxCols = MAX_COLS): Table {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let quoted = false;
  let started = false;
  let truncated = false;
  let cols = 0;
  const pushCell = () => {
    if (row.length < maxCols) row.push(cell);
    else truncated = true;
    cell = "";
    started = false;
  };
  const pushRow = () => {
    pushCell();
    if (row.length > 1 || row[0] !== "") {
      rows.push(row);
      cols = Math.max(cols, row.length);
    }
    row = [];
  };
  let i = text.charCodeAt(0) === 0xfeff ? 1 : 0;
  for (; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"') {
        if (text[i + 1] === '"') {
          cell += '"';
          i++;
        } else quoted = false;
      } else cell += c;
    } else if (c === '"' && !started) {
      quoted = true;
      started = true;
    } else if (c === delimiter) pushCell();
    else if (c === "\n" || c === "\r") {
      if (c === "\r" && text[i + 1] === "\n") i++;
      pushRow();
      if (rows.length >= maxRows) {
        // 残りに文字があれば途中まで
        if (text.slice(i + 1).trim() !== "") truncated = true;
        return { rows, cols, truncated, unclosed: false };
      }
    } else {
      cell += c;
      started = true;
    }
  }
  if (cell !== "" || row.length > 0 || started) pushRow();
  return { rows, cols, truncated, unclosed: quoted };
}

const NUM_RE = /^[-+]?(?:\d{1,3}(?:,\d{3})+|\d+)?(?:\.\d+)?(?:e[-+]?\d+)?%?$/i;
export function numberOf(s: string): number | null {
  const t = s.trim();
  if (!t || !/\d/.test(t) || !NUM_RE.test(t)) return null;
  const n = Number(t.replace(/,/g, "").replace(/%$/, ""));
  return Number.isFinite(n) ? n : null;
}

/** 数値の列か（空でない値がすべて数値。先頭500行で判定） */
export function numericColumns(rows: string[][], cols: number): boolean[] {
  return Array.from({ length: cols }, (_, c) => {
    let seen = false;
    for (const r of rows.slice(0, 500)) {
      const v = (r[c] ?? "").trim();
      if (v === "") continue;
      if (numberOf(v) === null) return false;
      seen = true;
    }
    return seen;
  });
}

export interface Sort {
  col: number;
  dir: 1 | -1;
}

/** 絞り込みと並べ替え。元の行番号（0始まり）を返す。空の値は常に最後。 */
export function viewRows(rows: string[][], query: string, sort: Sort | null, numeric: boolean[]): number[] {
  const q = query.trim().toLowerCase();
  const idx: number[] = [];
  rows.forEach((r, i) => {
    if (!q || r.some((v) => v.toLowerCase().includes(q))) idx.push(i);
  });
  if (!sort) return idx;
  const { col, dir } = sort;
  return idx.sort((a, b) => {
    const x = rows[a][col] ?? "";
    const y = rows[b][col] ?? "";
    if (x.trim() === "" || y.trim() === "") return (x.trim() === "" ? 1 : 0) - (y.trim() === "" ? 1 : 0) || a - b;
    const d = numeric[col] ? (numberOf(x) ?? 0) - (numberOf(y) ?? 0) : x.localeCompare(y, "ja");
    return d * dir || a - b;
  });
}

/** 列の幅（文字数。全角は2）。先頭と全体から均等に選んだ行で決め、極端に狭い・広い列を作らない */
export function columnWidths(rows: string[][], cols: number, min = 5, max = 42): number[] {
  const out = Array.from({ length: cols }, () => min);
  const step = Math.max(1, Math.floor(rows.length / 1000));
  for (let i = 0; i < rows.length; i += i < 200 ? 1 : step) {
    const r = rows[i];
    for (let c = 0; c < r.length; c++) {
      let w = 0;
      for (const ch of r[c]) {
        w += ch.charCodeAt(0) > 0xff ? 2 : 1;
        if (w >= max) break;
      }
      if (w > out[c]) out[c] = Math.min(max, w);
    }
  }
  return out;
}

export function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(n < 10 * 1024 ? 1 : 0)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}
