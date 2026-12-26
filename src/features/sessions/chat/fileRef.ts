// チャットに出たファイル参照（`src/a.ts:12`・`a.ts:190-215`・`a.ts#L5`）の判定（DEC-20261127-open-chat-file-refs）。
// 本文は信頼しない表示データなので、ここでは形だけを見る。実在するか・作業フォルダの中かはyoke側（file_ref_resolve）で確かめる。

import { viewKindOf } from "../../viewer/model";

export interface FileRef {
  /** 書かれていたままのパス（行の指定を除く） */
  path: string;
  line: number | null;
  endLine: number | null;
}

// 拡張子だけで判定してよいもの（スラッシュのない `a.ts` も参照とみなす）。`vim.fn.getcwd` のような名前を誤って拾わないため限定する
const KNOWN_EXT = new Set(
  "ts tsx mts cts js jsx mjs cjs json jsonc md mdx yml yaml toml ini cfg conf env rs py rb go java kt kts swift m mm c h cc cpp hpp cs php phtml css scss sass less html htm vue svelte astro sql sh bash zsh fish lua vim txt csv tsv xml plist lock gradle dart ex exs erl hs ml scala clj tf proto graphql gql twig blade neon dist markdown pdf png jpg jpeg gif webp svg".split(" "),
);

// 日本語などのファイル名も対象（実在の確認はyoke側で行う）
const PATH_RE = /^(?:~\/|\/|\.\/|(?:\.\.\/)+)?[\p{L}\p{M}\p{N}_@.+\-]+(?:\/[\p{L}\p{M}\p{N}_@.+\-]+)*$/u;

/** クリックでファイル表示を開くか。Markdown・CSV は行の指定があればエディタで該当行を見せる（PDF・画像に行はない） */
export function opensInViewer(path: string, line: number | null): boolean {
  const kind = viewKindOf(path);
  return kind !== null && (line === null || kind === "pdf" || kind === "image");
}

/** ファイル参照ならパスと行を返す。URL・空白を含むもの・拡張子のないものは対象外 */
export function parseFileRef(raw: string): FileRef | null {
  let s = raw.trim();
  if (!s || s.length > 300 || /\s/.test(s) || /^[a-z][a-z0-9+.-]*:\/\//i.test(s)) return null;
  let line: number | null = null;
  let endLine: number | null = null;
  // 行の指定：path:12 / path:12-34 / path:12:5（列） / path#L12 / path#L12-L34
  const m = /^(.*?)(?::(\d+)(?:[-–](\d+)|:\d+)?|#L(\d+)(?:-L?(\d+))?)$/.exec(s);
  if (m && m[1]) {
    s = m[1];
    line = Number(m[2] ?? m[4]);
    const end = m[3] ?? m[5];
    endLine = end ? Number(end) : null;
  }
  if (!PATH_RE.test(s)) return null;
  const last = s.split("/").pop() ?? "";
  const dot = last.lastIndexOf(".");
  if (dot <= 0 || dot === last.length - 1) return null;
  const ext = last.slice(dot + 1).toLowerCase();
  const hasDir = s.includes("/");
  if (!KNOWN_EXT.has(ext) && !(hasDir && /^[a-z0-9]{1,8}$/.test(ext))) return null;
  if (line !== null && (!Number.isFinite(line) || line <= 0)) line = null;
  return { path: s, line, endLine };
}

/**
 * ファイル参照が実在するかを、まとめて問い合わせる（DEC-20261128-link-only-existing-files）。同じ描画で出た参照を短い間だけ溜めて1回で聞く。
 * 見つかったものは覚えておく。見つからなかったものは ttlMs の後にもう一度聞く（後から作られることがあるため）。
 * 問い合わせに失敗したら、見つかったものとして扱う（開くときに改めて確かめる）。
 */
export function makeExistsChecker(
  fetch: (paths: string[]) => Promise<boolean[]>,
  opts: { delayMs?: number; ttlMs?: number; now?: () => number } = {},
): (path: string) => Promise<boolean> {
  const delay = opts.delayMs ?? 20;
  const ttl = opts.ttlMs ?? 15_000;
  const now = opts.now ?? (() => Date.now());
  const found = new Set<string>();
  const missing = new Map<string, number>();
  let queue: { path: string; resolve: (v: boolean) => void }[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;
  const flush = () => {
    timer = null;
    const batch = queue;
    queue = [];
    const paths = [...new Set(batch.map((b) => b.path))];
    for (let i = 0; i < paths.length; i += 200) {
      const part = paths.slice(i, i + 200);
      fetch(part)
        .then((res) => {
          part.forEach((p, j) => {
            if (res[j]) {
              found.add(p);
              missing.delete(p);
            } else missing.set(p, now());
          });
          for (const b of batch) if (part.includes(b.path)) b.resolve(!!res[part.indexOf(b.path)]);
        })
        .catch(() => {
          for (const b of batch) if (part.includes(b.path)) b.resolve(true);
        });
    }
  };
  return (path: string) => {
    if (found.has(path)) return Promise.resolve(true);
    const at = missing.get(path);
    if (at !== undefined && now() - at < ttl) return Promise.resolve(false);
    return new Promise<boolean>((resolve) => {
      queue.push({ path, resolve });
      if (!timer) timer = setTimeout(flush, delay);
    });
  };
}
