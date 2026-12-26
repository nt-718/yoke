import { call } from "../api/ipc";
import { tr } from "../i18n";
import { Children, createContext, isValidElement, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { frontMatterRows, splitFrontMatter } from "../frontMatter";
import { useNotifications } from "../notifications/store";
import { remarkFoldSections } from "../mdFold";
import { Icon } from "./Icon";

/** GFM（表・取り消し線・タスクリスト・URLの自動リンク）。CommonMarkだけでは表が段落になる */
const MD_PLUGINS = [remarkGfm];
const MD_FOLD_PLUGINS = [remarkGfm, remarkFoldSections];

/** たたんだ節を開く合図（⌘F で隠れた中の一致に移るとき。値が変わったら開く） */
const FoldReveal = createContext(0);

/** 見出しごとにたためる節（DEC-20261205-collapsible-replies）。見出しの左の ▾／▸ で開け閉めする（見出しの文字は押しても閉じない：選んでコメントできるように） */
function Fold({ children }: { children?: ReactNode }) {
  const reveal = useContext(FoldReveal);
  const [open, setOpen] = useState(true);
  const seen = useRef(reveal);
  useEffect(() => {
    if (seen.current === reveal) return;
    seen.current = reveal;
    setOpen(true);
  }, [reveal]);
  const kids = Children.toArray(children);
  const headAt = kids.findIndex((k) => isValidElement(k));
  const head = headAt >= 0 ? kids[headAt] : null;
  const rest = kids.filter((_, i) => i !== headAt);
  return (
    <details className="md-fold" open={open} onToggle={(e) => setOpen((e.currentTarget as HTMLDetailsElement).open)}>
      <summary className="md-fold-head" tabIndex={-1} onClick={(e) => e.preventDefault()}>
        <button type="button" className="md-fold-btn" aria-expanded={open} aria-label={open ? tr("この見出しの中をたたむ", "Collapse this section") : tr("この見出しの中を開く", "Expand this section")} title={open ? tr("たたむ", "Collapse") : tr("開く", "Expand")} onClick={() => setOpen(!open)} />
        {head}
      </summary>
      {rest}
    </details>
  );
}

/**
 * コードのコピー（DEC-20261205-copy-chat-code）。枠（.code-wrap）のホバー・フォーカスで右上に出す。
 * 記号は CSS で描き、本文の文字に混ぜない（⌘F の検索・コメントの選択・選んでコピーした文に入らないように）。
 */
export function CopyButton({ text, label, action }: { text: () => string; label?: string; action?: boolean }) {
  const toast = useNotifications((s) => s.toast);
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (!done) return;
    const t = setTimeout(() => setDone(false), 1500);
    return () => clearTimeout(t);
  }, [done]);
  const name = done ? tr("コピーしました", "Copied") : (label ?? tr("コピー", "Copy"));
  return (
    <button
      type="button"
      className={`${action ? "iconbtn msg-act" : "code-copy"}${done ? " done" : ""}`}
      aria-label={name}
      title={name}
      onClick={(e) => {
        e.stopPropagation();
        navigator.clipboard.writeText(text()).then(
          () => setDone(true),
          () => toast("error", tr("クリップボードへコピーできませんでした", "Couldn't copy to the clipboard")),
        );
      }}
    >
      {action && <Icon name={done ? "check-line" : "copy-line"} size={14} />}
    </button>
  );
}

/** Markdown のコードブロック（コピーのボタン付き）。offset があれば原文の行を付ける（DEC-20261204-markdown-comments） */
function CodeBlock({ node, offset, ...props }: any) {
  const ref = useRef<HTMLPreElement>(null);
  return (
    <div className="code-wrap">
      <pre ref={ref} {...props} {...(offset === undefined ? {} : lineAttrs(node, offset))} />
      <CopyButton text={() => (ref.current?.textContent ?? "").replace(/\n$/, "")} label={tr("コードをコピー", "Copy code")} />
    </div>
  );
}

const MD_COMPONENTS: Components = {
  pre: (props) => <CodeBlock {...props} />,
  a: ({ href, children }) => (
    <a
      href="#"
      onClick={(e) => {
        e.preventDefault();
        if (href && /^https?:\/\//.test(href)) call("open_external", { url: href }).catch(() => {});
      }}
      title={href}
    >
      {children}
    </a>
  ),
  img: ({ alt }) => <span className="md-img">{tr(<>[画像: {alt}]</>, <>[Image: {alt}]</>)}</span>,
  // 幅の広い表はペインの中で横にスクロールする（ペイン全体を広げない）
  table: ({ children }) => (
    <div className="md-table">
      <table>{children}</table>
    </div>
  ),
  // タスクリストのチェックボックスは表示だけ
  input: ({ type, checked }) => (type === "checkbox" ? <input type="checkbox" checked={!!checked} disabled readOnly /> : null),
};

/** 原文の行の属性（react-markdown が渡す node.position。1始まり） */
function lineAttrs(node: any, offset: number): Record<string, number> {
  const p = node?.position;
  return p ? { "data-l0": p.start.line + offset, "data-l1": p.end.line + offset } : {};
}

/** ブロックの要素に原文の行を付ける（選んだ文字から行を割り出す。DEC-20261204-markdown-comments） */
function linedComponents(offset: number): Components {
  const lined =
    (Tag: string) =>
    ({ node, ...props }: any) => {
      const T = Tag as any;
      return <T {...props} {...lineAttrs(node, offset)} />;
    };
  const out: Record<string, unknown> = {};
  for (const t of ["p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "tr", "td", "th"]) out[t] = lined(t);
  out.pre = (props: any) => <CodeBlock {...props} offset={offset} />;
  out.table = ({ node, children }: any) => (
    <div className="md-table" {...lineAttrs(node, offset)}>
      <table>{children}</table>
    </div>
  );
  return out as Components;
}

function safeDecode(s: string): string {
  try {
    return decodeURI(s);
  } catch {
    return s;
  }
}

/** コード・リンクの文字列をアプリ内の対象（ファイル等）として開く指定。test が真のものだけクリックできる */
export interface CodeLink {
  test: (text: string) => boolean;
  open: (text: string, e: React.MouseEvent | React.KeyboardEvent) => void;
  title?: string;
  /** 開ける対象か（ファイルが実在するか）。あれば、真のものだけをリンクにする（DEC-20261128-link-only-existing-files） */
  check?: (text: string) => Promise<boolean>;
  /** check が偽のときの説明 */
  missingTitle?: string;
}

/** check があれば結果を待ってからリンクにする。見つからないものは普通のコード・文字として出す（DEC-20261128-link-only-existing-files） */
function LinkIfExists({ codeLink, target, children }: { codeLink: CodeLink; target: string; children: (linked: boolean, title?: string) => ReactNode }) {
  const [ok, setOk] = useState<boolean | null>(codeLink.check ? null : true);
  useEffect(() => {
    if (!codeLink.check) return;
    let alive = true;
    codeLink
      .check(target)
      .then((v) => alive && setOk(v))
      .catch(() => alive && setOk(true));
    return () => {
      alive = false;
    };
  }, [codeLink, target]);
  return <>{children(ok === true, ok === false ? codeLink.missingTitle : undefined)}</>;
}

/**
 * 安全なMarkdown表示（HTMLは解釈しない。リンクはhttp(s)のみ外部ブラウザで開く）。
 * codeLink を渡すと、1行のインラインコードと http(s) 以外のリンクのうち test が真のものをクリックで開ける（チャットのファイル参照。DEC-20261127-open-chat-file-refs）。
 */
export function Markdown({ text, codeLink, onAnchor, renderImage, sourceLines, foldHeadings, revealKey }: { text: string; codeLink?: CodeLink; /** 文書の中の見出しへのリンク（#…） */ onAnchor?: (id: string) => void; /** 画像の表示（省略は代わりの文字だけ） */ renderImage?: (src: string, alt: string) => ReactNode; /** 段落などのブロックに原文の行（data-l0・data-l1）を付ける。値は text の前にある行の数（コメント。DEC-20261204-markdown-comments） */ sourceLines?: number; /** 見出しごとにたためるようにする（チャットの返答。DEC-20261205-collapsible-replies） */ foldHeadings?: boolean; /** 変わったら、たたんだ節をすべて開く（⌘F の一致へ移るとき） */ revealKey?: number }) {
  const anchorRef = useRef(onAnchor);
  anchorRef.current = onAnchor;
  const components = useMemo<Components>(() => {
    const img: Components["img"] = renderImage ? ({ src, alt }) => <>{renderImage(safeDecode(typeof src === "string" ? src : ""), alt ?? "")}</> : MD_COMPONENTS.img;
    const base: Components = { ...MD_COMPONENTS, img, ...(sourceLines === undefined ? {} : linedComponents(sourceLines)), ...(foldHeadings ? { details: Fold as Components["details"] } : {}) };
    if (!codeLink) return base;
    const linkProps = (target: string) => ({
      role: "link",
      tabIndex: 0,
      title: codeLink.title ?? target,
      onClick: (e: React.MouseEvent) => {
        e.preventDefault();
        codeLink.open(target, e);
      },
      onKeyDown: (e: React.KeyboardEvent) => {
        if (e.key === "Enter") {
          e.preventDefault();
          codeLink.open(target, e);
        }
      },
    });
    return {
      ...base,
      code: ({ className, children }) => {
        const t = typeof children === "string" ? children : Array.isArray(children) && children.every((c) => typeof c === "string") ? children.join("") : null;
        if (!className && t !== null && !t.includes("\n") && codeLink.test(t)) {
          return (
            <LinkIfExists codeLink={codeLink} target={t}>
              {(linked, title) =>
                linked ? (
                  <code className="code-link" {...linkProps(t)}>
                    {children}
                  </code>
                ) : (
                  <code title={title}>{children}</code>
                )
              }
            </LinkIfExists>
          );
        }
        return <code className={className}>{children}</code>;
      },
      a: ({ href, children }) => {
        const target = href ? safeDecode(href) : "";
        if (target.startsWith("#") && anchorRef.current) {
          return (
            <a
              href="#"
              onClick={(e) => {
                e.preventDefault();
                anchorRef.current?.(target.slice(1));
              }}
            >
              {children}
            </a>
          );
        }
        if (target && !/^https?:\/\//.test(target) && codeLink.test(target)) {
          return (
            <LinkIfExists codeLink={codeLink} target={target}>
              {(linked, title) =>
                linked ? (
                  <a href="#" className="code-link-a" {...linkProps(target)}>
                    {children}
                  </a>
                ) : (
                  <span title={title}>{children}</span>
                )
              }
            </LinkIfExists>
          );
        }
        const A = MD_COMPONENTS.a as any;
        return <A href={href}>{children}</A>;
      },
    };
  }, [codeLink, renderImage, sourceLines, foldHeadings]);
  return (
    <div className="md">
      <FoldReveal.Provider value={revealKey ?? 0}>
        <ReactMarkdown skipHtml remarkPlugins={foldHeadings ? MD_FOLD_PLUGINS : MD_PLUGINS} components={components}>
          {text}
        </ReactMarkdown>
      </FoldReveal.Provider>
    </div>
  );
}

/** ファイル全体のMarkdown。先頭の frontmatter を表にして、本文の前に出す（DEC-20261202-frontmatter-table） */
export function MarkdownFile({ text, sourceLines, ...rest }: Parameters<typeof Markdown>[0]) {
  const { meta, body } = useMemo(() => splitFrontMatter(text), [text]);
  // 本文の行は、frontmatter の行の分だけ後ろにずれる
  const skipped = sourceLines === undefined ? 0 : text.slice(0, text.length - body.length).split("\n").length - 1;
  return (
    <>
      {meta !== null && <FrontMatter meta={meta} />}
      <Markdown text={body} {...rest} sourceLines={sourceLines === undefined ? undefined : sourceLines + skipped} />
    </>
  );
}

/** キーと値に分けられない書き方なら、原文のまま出す */
function FrontMatter({ meta }: { meta: string }) {
  const rows = useMemo(() => frontMatterRows(meta), [meta]);
  if (meta.trim() === "") return null;
  if (!rows?.length)
    return (
      <pre className="frontmatter" aria-label="frontmatter">
        {meta}
      </pre>
    );
  return (
    <table className="frontmatter" aria-label="frontmatter">
      <tbody>
        {rows.map((r, i) => (
          <tr key={i}>
            <th scope="row">{r.key}</th>
            <td>{r.value || <span className="dim">—</span>}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
