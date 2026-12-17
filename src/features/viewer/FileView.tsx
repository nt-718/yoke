// ファイル表示ペインの中身（DEC-82）。作業フォルダの中のファイルを読み取り専用で見る。
// Markdown・CSV・PDF・画像・HTML（DEC-87）は整えて、ほかの文字のファイルは行番号を付けてそのまま（DEC-91）。
// エージェントやエディタが書き換えたら、表示中のものを自動で読み直す。
import { lazy, Suspense, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { call, errorMessage, IpcError } from "../../shared/ipc";
import { useUi } from "../../shared/store";
import { fmtRelative } from "../../shared/format";
import { Button, Icon, Loading, MarkdownFile } from "../../shared/ui";
import { useFileLink } from "../sessions/fileLink";
import { openFileInEditor } from "../workspace/actions";
import { useEditorLabel } from "../workspace/editorName";
import { CsvView } from "./CsvView";
import { HtmlView } from "./HtmlView";
import { bytesOf, decodeText, fmtBytes, fileKindOf, headingSlug, isTextKind, KIND_LABEL, resolveRelative, textLines, viewKindOf, type FileKind } from "./model";
import { tr } from "../../shared/i18n";
import { sessionLabel } from "../../shared/format";
import { useQuery } from "../../shared/useQuery";
import { openRunInWorkspace, useWorkspace } from "../workspace/store";
import * as L from "../workspace/layout";
import { cmtAttrs } from "../comments/dom";
import { useCommentable, useCommentPaint } from "../comments/Comments";
import { runBox, useComments } from "../comments/store";
import type { CommentSource } from "../comments/model";

const PdfView = lazy(() => import("./PdfView").then((m) => ({ default: m.PdfView })));
const POLL_MS = 2000;

interface Loaded {
  rev: string;
  kind: FileKind;
  mime: string;
  size: number;
  modifiedAt: string | null;
  display: string;
  base64: string;
}

/** 読み込みと、変更の検知（画面が見えている間だけ）。読めなくなっても、直前の内容は残す */
function useFile(target: string, path: string): { file: Loaded | null; error: string | null; gone: boolean } {
  const [file, setFile] = useState<Loaded | null>(null);
  const [err, setErr] = useState<{ message: string; gone: boolean } | null>(null);
  useEffect(() => {
    let alive = true;
    let rev: string | null = null;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const tick = async () => {
      if (document.visibilityState === "visible") {
        try {
          const r = await call<any>("file_view", { target, path, knownRev: rev });
          if (!alive) return;
          setErr(null);
          if (!r.unchanged) {
            rev = r.rev;
            setFile(r);
          }
        } catch (e) {
          if (!alive) return;
          setErr({ message: errorMessage(e), gone: e instanceof IpcError && e.code === "NOT_FOUND" });
        }
      }
      if (alive) timer = setTimeout(tick, POLL_MS);
    };
    void tick();
    return () => {
      alive = false;
      if (timer) clearTimeout(timer);
    };
  }, [target, path]);
  return { file, error: err?.message ?? null, gone: err?.gone ?? false };
}

interface FileViewProps {
  target: string;
  path: string;
  /** 文書のリンクをたどる前のファイル */
  back: string[];
  /** 同じ場所で別のファイルを開く（リンク・戻る） */
  onOpen: (path: string, back: string[], line?: number) => void;
  /** 行の指定のあるリンクも同じ場所で開く（onOpen が行を扱えるとき） */
  openLines?: boolean;
  /** 見せる行（文字のファイルだけ） */
  line?: number;
  /** 「編集」で開く先（省略時はワークスペースのエディタ） */
  onEdit?: (path: string) => void;
}

export function FileView({ target, path, back, onOpen, openLines, line, onEdit }: FileViewProps) {
  const toast = useUi((s) => s.toast);
  const editorName = useEditorLabel();
  const { file, error, gone } = useFile(target, path);
  const [source, setSource] = useState(false);
  const kind = fileKindOf(path);
  const dest = useCommentDest(target, path, kind === "markdown", file?.display ?? null);
  const textual = isTextKind(kind);
  const formatted = textual && kind !== "text";
  const bytes = useMemo(() => (file ? bytesOf(file.base64) : null), [file]);
  const decoded = useMemo(() => (bytes && textual ? decodeText(bytes) : null), [bytes, textual]);
  const reveal = () => call("open_in_app", { target, app: null, kind: "finder", path }).catch((e) => toast("error", errorMessage(e)));
  const openDefault = () => call("open_in_app", { target, app: "default", kind: null, path }).catch((e) => toast("error", errorMessage(e)));
  return (
    <div className="file-view">
      <div className="file-bar row small">
        {back.length > 0 && (
          <button className="iconbtn" title={tr(`戻る：${back[back.length - 1]}`, `Back: ${back[back.length - 1]}`)} aria-label={tr("前のファイルへ戻る", "Back to the previous file")} onClick={() => onOpen(back[back.length - 1], back.slice(0, -1))}>
            <Icon name="back" size={13} />
          </button>
        )}
        <span className="mono ellipsis grow" title={file?.display ?? path}>
          {path}
        </span>
        {file && (
          <span className="dim file-meta">
            {tr(<>{KIND_LABEL[file.kind]} ・ {fmtBytes(file.size)}</>, <>{KIND_LABEL[file.kind]} · {fmtBytes(file.size)}</>)}
            {decoded && decoded.encoding !== "UTF-8" ? tr(` ・ ${decoded.encoding}`, ` · ${decoded.encoding}`) : ""}
            {file.modifiedAt ? tr(` ・ ${fmtRelative(file.modifiedAt)}`, ` · ${fmtRelative(file.modifiedAt)}`) : ""}
          </span>
        )}
        {dest.count > 0 && dest.runId && (
          <span className="row small cmt-dest-wrap" title={tr("コメントは送り先の入力欄にあります", "The comments are in the destination's message box")}>
            <Icon name="comment" size={12} />
            {dest.count}
            {dest.options.length > 1 ? (
              <select className="cmt-dest" value={dest.runId} aria-label={tr("送り先", "Send to")} onChange={(e) => dest.choose(e.target.value)}>
                {dest.options.map((o) => (
                  <option key={o.runId} value={o.runId}>
                    {o.label}
                  </option>
                ))}
              </select>
            ) : (
              <span className="ellipsis cmt-dest">{dest.options[0]?.label}</span>
            )}
            <Button size="sm" variant="ghost" icon="jump" title={tr("送り先のセッションを開く", "Open the session to send to")} onClick={() => openRunInWorkspace(dest.runId!)} />
          </span>
        )}
        {formatted && (
          <Button size="sm" variant="ghost" icon={source ? "eye" : "source"} title={source ? tr("プレビュー（整えた表示に戻す）", "Preview (back to the formatted view)") : tr("原文（ファイルの文字をそのまま表示する）", "Source (show the file's raw text)")} onClick={() => setSource(!source)} />
        )}
        {kind === "html" && (
          <Button size="sm" variant="ghost" icon="globe" title={tr("ブラウザで開く（スクリプトも動く。macOSで.htmlを開くアプリ）", "Open in the browser (scripts run; the app macOS uses for .html)")} onClick={openDefault} />
        )}
        {textual && !(error && !file) && (
          <Button size="sm" variant="ghost" icon="code" title={tr(`編集（${editorName} で開く）`, `Edit (open in ${editorName})`)} onClick={() => (onEdit ? onEdit(path) : void openFileInEditor(target, path))} />
        )}
        {/* どの種類のファイルでも、Finder でそのファイルを選んだ状態で開ける（DEC-208） */}
        <Button size="sm" variant="ghost" icon="finder" title={tr("Finder で表示", "Show in Finder")} onClick={reveal} />
      </div>
      {error && (
        <div className="file-note" role="alert">
          {file ? (gone ? tr("ファイルなし（前回の内容）", "File missing (showing the last content)") : tr(`${error}（前回の内容）`, `${error} (showing the last content)`)) : error}
          {!file && !gone && (
            <div className="row" style={{ marginTop: 8 }}>
              <Button size="sm" icon="finder" title={tr("Finder で表示", "Show in Finder")} onClick={reveal} />
            </div>
          )}
        </div>
      )}
      {!file && !error && <Loading />}
      {file && bytes && (
        <>
          {decoded && source && <pre className="file-source">{decoded.text}</pre>}
          {decoded && !source && kind === "markdown" && <MarkdownDoc target={target} path={path} text={decoded.text} openLines={openLines} onOpen={(p, l) => onOpen(p, [...back, path], l)} comment={dest.runId ? { box: runBox(dest.runId), source: dest.source } : null} />}
          {decoded && kind === "text" && <TextDoc text={decoded.text} line={line} />}
          {decoded && kind === "csv" && (
            // 原文との切替で、絞り込み・並べ替えを失わない
            <div className="file-keep" hidden={source}>
              <CsvView path={path} text={decoded.text} />
            </div>
          )}
          {kind === "pdf" && (
            <Suspense fallback={<Loading label={tr("PDFを読み込み中", "Loading PDF")} />}>
              <PdfView bytes={bytes} />
            </Suspense>
          )}
          {decoded && !source && kind === "html" && <HtmlView target={target} path={path} text={decoded.text} />}
          {kind === "image" && <ImageDoc src={`data:${file.mime};base64,${file.base64}`} alt={path} />}
        </>
      )}
    </div>
  );
}

const CODE_LINE_H = 20;
const CODE_PAD = 8;

/** 文字のファイル（コード・設定など）。行番号を付けてそのまま出す */
function TextDoc({ text, line }: { text: string; line?: number }) {
  const lines = useMemo(() => textLines(text), [text]);
  const nums = useMemo(() => lines.map((_, i) => i + 1).join("\n"), [lines]);
  const body = useMemo(() => lines.join("\n"), [lines]);
  const box = useRef<HTMLDivElement>(null);
  const hit = line && line <= lines.length ? line : null;
  useEffect(() => {
    const el = box.current;
    if (el && hit) el.scrollTop = Math.max(0, (hit - 1) * CODE_LINE_H - el.clientHeight / 3);
  }, [hit]);
  if (text === "") return <div className="file-note">{tr("空", "Empty")}</div>;
  return (
    <div className="file-code" ref={box} tabIndex={0} aria-label={tr("ファイルの中身", "File contents")} style={{ lineHeight: `${CODE_LINE_H}px` }}>
      <pre className="file-code-num" aria-hidden="true" style={{ padding: `${CODE_PAD}px 10px` }}>
        {nums}
      </pre>
      <div className="file-code-body">
        {hit && <div className="file-code-hit" style={{ top: CODE_PAD + (hit - 1) * CODE_LINE_H, height: CODE_LINE_H }} />}
        <pre style={{ padding: `${CODE_PAD}px 16px 32px 10px` }}>{body}</pre>
      </div>
    </div>
  );
}

/**
 * ファイルへのコメント（DEC-129）の送り先：そのファイルを開いたセッション（run: の場所）→ 今のタブのセッション → ほかのワークスペースのセッション → 稼働中のほかのセッション。
 * コメントがあるうちは、それを入れたセッションを送り先に保つ（そのセッションが終わったら次の候補へ移す）。
 */
function useCommentDest(target: string, path: string, enabled: boolean, display: string | null) {
  const live = useQuery(["runs", "sessions"], () => (enabled ? call<any[]>("session_list", { filter: { liveOnly: true } }) : Promise.resolve([])), [enabled]);
  const ws = useWorkspace((s) => s.ws);
  const boxes = useComments((s) => s.boxes);
  const move = useComments((s) => s.move);
  const [pick, setPick] = useState<string | null>(null);
  const key = `file:${target}:${path}`;
  const options = useMemo(() => {
    const own = target.startsWith("run:") ? target.slice(4) : null;
    const tab = L.activeTab(ws);
    const inTab = new Set(tab ? L.panesOf(tab.root).flatMap((p) => (p.runId ? [p.runId] : [])) : []);
    const inWs = new Set(L.allRunIds(ws));
    const rank = (id: string) => (id === own ? 0 : inTab.has(id) ? 1 : inWs.has(id) ? 2 : 3);
    return (live.data ?? []).map((r) => ({ runId: String(r.runId), label: sessionLabel(r) })).sort((a, b) => rank(a.runId) - rank(b.runId));
  }, [live.data, ws, target]);
  const valid = (id: string | null) => !!id && options.some((o) => o.runId === id);
  const holder =
    Object.keys(boxes)
      .find((b) => b.startsWith("run:") && boxes[b].some((c) => c.source.key === key))
      ?.slice(4) ?? null;
  const runId = valid(pick) ? pick : valid(holder) ? holder : (options[0]?.runId ?? null);
  // 送り先のセッションの場所（run:）で開いたファイルなら相対パス、それ以外はフルパス（ホームは ~）で伝える
  const label = runId && target === `run:${runId}` ? path : (display ?? path);
  useEffect(() => {
    if (holder && runId && holder !== runId) move(runBox(holder), runBox(runId), key, label);
  }, [holder, runId, key, label, move]);
  const count = runId ? (boxes[runBox(runId)] ?? []).filter((c) => c.source.key === key).length : 0;
  const source: CommentSource = { kind: "file", key, label };
  return { runId, options, count, source, choose: setPick };
}

function MarkdownDoc({ target, path, text, openLines, onOpen, comment }: { target: string; path: string; text: string; openLines?: boolean; onOpen: (path: string, line?: number) => void; comment: { box: string; source: CommentSource } | null }) {
  const box = useRef<HTMLDivElement>(null);
  useCommentable(box, comment?.box ?? null);
  useCommentPaint(box, comment?.box ?? null, text);
  const { link, chooser } = useFileLink(target, { path, open: onOpen, lines: openLines });
  const onAnchor = (id: string) => {
    const heads = box.current?.querySelectorAll<HTMLElement>("h1,h2,h3,h4,h5,h6") ?? [];
    const want = headingSlug(id);
    [...heads].find((h) => headingSlug(h.textContent ?? "") === want)?.scrollIntoView({ block: "start" });
  };
  const renderImage = useMemo(() => (src: string, alt: string): ReactNode => <DocImage target={target} from={path} src={src} alt={alt} />, [target, path]);
  return (
    <div className="file-doc" ref={box} tabIndex={0}>
      <article {...(comment ? cmtAttrs(comment.source) : {})}>
        <MarkdownFile text={text} codeLink={link} onAnchor={onAnchor} renderImage={renderImage} sourceLines={0} />
      </article>
      {chooser}
    </div>
  );
}

/** 文書の中の画像。作業フォルダの中の画像だけ表示する（外部のURLは読み込まない） */
function DocImage({ target, from, src, alt }: { target: string; from: string; src: string; alt: string }) {
  const rel = resolveRelative(from, src);
  const path = rel && viewKindOf(rel) === "image" ? rel : null;
  const [url, setUrl] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    setUrl(null);
    setNote(null);
    if (!path) {
      setNote(/^https?:/i.test(src) ? tr("外部の画像は読み込みません", "External images aren't loaded") : tr("表示できません", "Can't be displayed"));
      return;
    }
    call<any>("file_view", { target, path, knownRev: null })
      .then((r) => alive && setUrl(`data:${r.mime};base64,${r.base64}`))
      .catch((e) => alive && setNote(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [target, path, src]);
  if (url) return <img className="doc-img" src={url} alt={alt} />;
  return (
    <span className="md-img" title={src}>
      {tr(<>[画像: {alt || src}</>, <>[Image: {alt || src}</>)}
      {note ? tr(`（${note}）`, ` (${note})`) : ""}]
    </span>
  );
}

function ImageDoc({ src, alt }: { src: string; alt: string }) {
  const [actual, setActual] = useState(false);
  const [dim, setDim] = useState("");
  const [failed, setFailed] = useState(false);
  if (failed) return <div className="file-note" role="alert">{tr("画像を表示できません（壊れている可能性があります）", "Can't display the image (it may be damaged)")}</div>;
  return (
    <div className="file-image">
      <button className={actual ? "actual" : ""} title={actual ? tr("画面に合わせる", "Fit to window") : tr("実際の大きさで表示", "Show actual size")} onClick={() => setActual(!actual)}>
        <img src={src} alt={alt} onError={() => setFailed(true)} onLoad={(e) => setDim(`${e.currentTarget.naturalWidth} × ${e.currentTarget.naturalHeight}`)} />
      </button>
      {dim && <div className="dim small">{dim}</div>}
    </div>
  );
}
