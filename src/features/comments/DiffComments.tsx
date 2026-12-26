// 差分の行へのコメント（DEC-20261223-diff-line-comments）。行にマウスを乗せると行番号の左にボタンを1つだけ出し、押すとその行に書く欄を開く。
// 文字を選んで付ける［コメント］・右クリックは Markdown と同じ仕組み（dom.ts）。
// 差分（children）はこの部品の状態が変わっても描き直さない（大きな差分でもホバーを軽く保つ）。
import { useRef, useState, type MouseEvent, type ReactNode } from "react";
import { Icon } from "../../shared/ui";
import { tr } from "../../shared/i18n";
import { cmtAttrs, draftFromRow } from "./dom";
import { useCommentable, useCommentPaint } from "./Comments";
import { linesLabel, sameLines, type CommentSource } from "./model";
import { useComments } from "./store";

interface Hover {
  row: HTMLElement;
  top: number;
  height: number;
  label: string;
}

/** box：送り先（null なら付けられない）。version：差分の文（変わったら色を付け直す） */
export function DiffComments({ box, source, version, children }: { box: string | null; source: CommentSource; version: string; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [hover, setHover] = useState<Hover | null>(null);
  const editing = useComments((s) => s.editing !== null);
  useCommentable(ref, box);
  useCommentPaint(ref, box, version);
  const onOver = (e: MouseEvent) => {
    const el = e.target as Element;
    if (!box || !ref.current || el.closest(".diff-cmt-btn")) return;
    const row = el.closest<HTMLElement>(".dl[data-l0]");
    if (row === (hover?.row ?? null)) return;
    const d = row && draftFromRow(row);
    if (!row || !d?.lines) return setHover(null);
    const r = row.getBoundingClientRect();
    setHover({ row, top: r.top - ref.current.getBoundingClientRect().top, height: r.height, label: linesLabel(d.lines, d.side) });
  };
  const open = () => {
    const d = hover?.row.isConnected ? draftFromRow(hover.row) : null;
    if (!box || !hover || !d) return;
    const r = hover.row.getBoundingClientRect();
    // もう付けてある行なら、それを直す
    const cur = (useComments.getState().boxes[box] ?? []).find((c) => c.source.key === source.key && sameLines(c, d));
    useComments.getState().setEditing({ ...(cur ?? { ...d, source }), box, id: cur?.id ?? null, note: cur?.note ?? "", rect: { left: r.left, top: r.top, right: r.right, bottom: r.bottom } });
  };
  return (
    <div ref={ref} className="diff-cmt" {...cmtAttrs(source)} onMouseOver={onOver} onMouseLeave={() => setHover(null)} onScrollCapture={() => hover && setHover(null)}>
      {children}
      {/* 書いている間は出さない（書きかけを別の行で置き換えない） */}
      {box && hover && !editing && (
        <button className="diff-cmt-btn" style={{ top: hover.top, height: hover.height }} title={tr(`${hover.label}にコメントを付けます`, `Comment on ${hover.label}`)} aria-label={tr(`${hover.label}にコメント`, `Comment on ${hover.label}`)} onClick={open}>
          <Icon name="comment" size={12} />
        </button>
      )}
    </div>
  );
}
