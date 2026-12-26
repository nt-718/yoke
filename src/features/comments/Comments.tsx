// Markdownへのコメント（DEC-20261204-markdown-comments）の画面：選んだ文字のそばの［コメント］、書く欄、付けたコメントのチップ。
// 書く欄と［コメント］はアプリに1つ（CommentHost）。チャット・計画のカード・ファイル表示・差分は useCommentable で範囲を登録する。
import { useEffect, useId, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Button, Icon } from "../../shared/ui";
import { tr } from "../../shared/i18n";
import { isImeComposing } from "../../shared/ime";
import { clipQuote, linesLabel, type MdComment } from "./model";
import { offerFromSelection, paintComments, registerRoot, revealComment, unpaint } from "./dom";
import { useBoxComments, useComments, type Editing, type Rect } from "./store";

/** ref の中の文書にコメントを付けられるようにする（box：送り先。null なら付けられない） */
export function useCommentable(ref: RefObject<HTMLElement | null>, box: string | null) {
  useEffect(() => {
    const el = ref.current;
    if (!el || !box) return;
    return registerRoot(el, box);
  }, [ref, box]);
}

/** ref の中の文書のうち、box のコメントがある箇所に色を付ける。version が変わったら（文書の再描画）付け直す */
export function useCommentPaint(ref: RefObject<HTMLElement | null>, box: string | null, version: unknown): Set<string> {
  const owner = useId();
  const comments = useBoxComments(box);
  const [found, setFound] = useState<Set<string>>(() => new Set());
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const f = paintComments(owner, el, comments);
    setFound((prev) => (sameSet(prev, f) ? prev : f));
  }, [owner, ref, comments, version]);
  useEffect(() => () => unpaint(owner), [owner]);
  return found;
}

function sameSet(a: Set<string>, b: Set<string>): boolean {
  return a.size === b.size && [...a].every((x) => b.has(x));
}

/** 右クリックのメニューの「コメント」（選んだ文字がコメントを付けられる文書の中にあるときだけ） */
export function commentMenuAction(): (() => void) | null {
  const o = offerFromSelection();
  if (!o) return null;
  return () => useComments.getState().setEditing({ ...o, id: null, note: "" });
}

/** 付けたコメントのチップ（入力欄の添付と同じ行に出す）。押すと箇所を見せて、直す欄を開く */
export function CommentChips({ box, comments }: { box: string; comments: MdComment[] }) {
  const setEditing = useComments((s) => s.setEditing);
  const remove = useComments((s) => s.remove);
  return (
    <>
      {comments.map((c) => (
        <div key={c.id} className="att-chip cmt-chip">
          <button
            className="cmt-chip-main"
            title={`${clipQuote(c.quote, 120)}\n→ ${c.note}`}
            onClick={(e) => {
              revealComment(c.id);
              const r = e.currentTarget.getBoundingClientRect();
              setEditing({ box, id: c.id, source: c.source, quote: c.quote, lines: c.lines, side: c.side, note: c.note, rect: { left: r.left, top: r.top, right: r.right, bottom: r.bottom } });
            }}
          >
            <Icon name="comment" size={12} />
            <span className="ellipsis">{c.note}</span>
          </button>
          <button className="iconbtn" aria-label={tr(`コメント「${c.note}」を外す`, `Remove comment "${c.note}"`)} title={tr("外す", "Remove")} onClick={() => remove(box, [c.id])}>
            ×
          </button>
        </div>
      ))}
    </>
  );
}

/** アプリに1つ。選択を見て［コメント］を出し、書く欄を開く */
export function CommentHost() {
  const offer = useComments((s) => s.offer);
  const editing = useComments((s) => s.editing);
  useEffect(() => {
    let raf = 0;
    let idle: ReturnType<typeof setTimeout> | undefined;
    // ドラッグ中は出さない（離したときに出す）
    let dragging = false;
    const check = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        const st = useComments.getState();
        if (st.editing) return;
        const o = offerFromSelection();
        if (o || st.offer) st.setOffer(o);
      });
    };
    const onDown = (e: MouseEvent) => {
      if (e.button === 0) dragging = true;
    };
    const onUp = (e: MouseEvent) => {
      if (e.button !== 0) return;
      dragging = false;
      check();
    };
    // キー・読み上げ（VoiceOver）での選択は、変わり終わってから出す
    const onSelection = () => {
      const st = useComments.getState();
      if (idle) clearTimeout(idle);
      if (st.offer && (window.getSelection()?.isCollapsed ?? true)) st.setOffer(null);
      else if (!dragging) idle = setTimeout(check, 300);
    };
    // スクロール・大きさの変化では、選択に付いていく
    const follow = () => {
      if (useComments.getState().offer) check();
    };
    const hide = () => {
      if (useComments.getState().offer) useComments.getState().setOffer(null);
    };
    document.addEventListener("mousedown", onDown, true);
    document.addEventListener("mouseup", onUp, true);
    document.addEventListener("selectionchange", onSelection);
    window.addEventListener("scroll", follow, true);
    window.addEventListener("resize", follow);
    window.addEventListener("blur", hide);
    return () => {
      cancelAnimationFrame(raf);
      if (idle) clearTimeout(idle);
      document.removeEventListener("mousedown", onDown, true);
      document.removeEventListener("mouseup", onUp, true);
      document.removeEventListener("selectionchange", onSelection);
      window.removeEventListener("scroll", follow, true);
      window.removeEventListener("resize", follow);
      window.removeEventListener("blur", hide);
    };
  }, []);
  return (
    <>
      {offer &&
        !editing &&
        createPortal(
          <button
            className="cmt-offer"
            style={offerPos(offer.rect)}
            title={tr("選んだ部分にコメントを付けます", "Comment on the selected text")}
            // 選択を消さない
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => useComments.getState().setEditing({ ...offer, id: null, note: "" })}
          >
            <Icon name="comment" size={12} /> {tr("コメント", "Comment")}
          </button>,
          document.body,
        )}
      {editing && <Editor key={`${editing.box}:${editing.id ?? "new"}:${editing.quote}`} e={editing} />}
    </>
  );
}

const OFFER_H = 24;

function offerPos(r: Rect): { left: number; top: number } {
  const top = r.top - OFFER_H - 6 >= 4 ? r.top - OFFER_H - 6 : r.bottom + 6;
  return { left: Math.max(4, Math.min(r.right - 40, window.innerWidth - 110)), top };
}

function Editor({ e }: { e: Editing }) {
  const [note, setNote] = useState(e.note);
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const st = useComments.getState();
  const close = () => st.setEditing(null);
  const save = () => {
    const n = note.trim();
    if (!n) return;
    st.save(e.box, e.id, e, n);
    if (!e.id) window.getSelection()?.removeAllRanges();
    close();
  };
  // 選択（チップ・行）の下に出す。入らなければ上に。
  // 位置が決まるまでは透明にする（visibility: hidden にすると autoFocus が効かず、開いてすぐ書けない）
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const h = el.offsetHeight;
    const w = el.offsetWidth;
    const below = e.rect.bottom + 6;
    const top = below + h <= window.innerHeight - 4 ? below : Math.max(4, e.rect.top - h - 6);
    setPos({ left: Math.max(4, Math.min(e.rect.left, window.innerWidth - w - 4)), top });
  }, [e.rect]);
  // 外を押したら閉じる。書きかけ（変えた）なら閉じない（失わない）
  const dirty = note.trim() !== e.note.trim();
  useEffect(() => {
    const onDown = (ev: MouseEvent) => {
      if (ref.current?.contains(ev.target as Node)) return;
      if (!dirty) useComments.getState().setEditing(null);
    };
    document.addEventListener("mousedown", onDown, true);
    return () => document.removeEventListener("mousedown", onDown, true);
  }, [dirty]);
  return createPortal(
    <div ref={ref} className="cmt-pop" role="dialog" aria-label={tr("コメント", "Comment")} style={{ left: pos?.left ?? e.rect.left, top: pos?.top ?? e.rect.bottom + 6, opacity: pos ? 1 : 0 }}>
      <div className="cmt-pop-quote ellipsis" title={e.quote}>
        {/* 差分の行は短く、引用だけではどこか分かりにくい */}
        {e.source.kind === "diff" && e.lines ? <b className="cmt-pop-lines">{linesLabel(e.lines, e.side)}</b> : null}
        {clipQuote(e.quote, 80)}
      </div>
      <textarea
        autoFocus
        rows={3}
        value={note}
        placeholder={tr("コメント", "Comment")}
        aria-label={tr("コメント", "Comment")}
        title={tr("Enterで決定・⇧Enterで改行・Escでやめる", "Enter to save, ⇧Enter for a new line, Esc to cancel")}
        onChange={(ev) => setNote(ev.target.value)}
        onKeyDown={(ev) => {
          if (isImeComposing(ev)) return;
          if (ev.key === "Escape") {
            ev.preventDefault();
            ev.stopPropagation();
            close();
          } else if (ev.key === "Enter" && !ev.shiftKey) {
            ev.preventDefault();
            save();
          }
        }}
      />
      <div className="row cmt-pop-actions">
        {e.id && (
          <Button size="sm" variant="ghost" onClick={() => st.remove(e.box, [e.id!])}>
            {tr("外す", "Remove")}
          </Button>
        )}
        <span className="spacer" />
        <Button size="sm" variant="ghost" onClick={close}>
          {tr("やめる", "Cancel")}
        </Button>
        <Button size="sm" variant="primary" disabled={!note.trim()} onClick={save}>
          {e.id ? tr("保存", "Save") : tr("追加", "Add")}
        </Button>
      </div>
    </div>,
    document.body,
  );
}
