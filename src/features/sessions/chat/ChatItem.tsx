import { cmtAttrs } from "../../comments/dom";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { CopyButton, Icon, Markdown, type CodeLink } from "../../../shared/ui";
import { splitAttachmentMentions } from "./composer/attachments";
import { tr } from "../../../shared/i18n";
import { foldLongText } from "./longText";
import { fmtTime } from "../../../shared/format";
import { AgentCard, CmdLine, SkillCard } from "../activity/AgentCard";
import { heavyLevel, type Growth } from "../activity/agentsView";
import { fmtTokens } from "../../../shared/format";
import { type Bookmark } from "./bookmarks";
import { type Item } from "./model";
import { MsgImages } from "./MessageImages";
import { ToolCard } from "./ToolCard";
import { BookmarkToggle } from "./BookmarkMenu";

/** reveal：検索で開く合図（0 は開かない）。onResize：長い依頼を開閉して高さが変わった */
export function ChatItem({ runId, it, pendingTool, codeLink, reveal, growth, onFork, bookmarks, onResize }: { runId: string; it: Item; pendingTool: boolean; codeLink: CodeLink; reveal: number; growth?: Growth; onFork?: (itemId: string) => void; bookmarks?: Map<string, Bookmark>; onResize?: () => void }) {
  const mark = bookmarks?.get(it.id);
  const markButton = bookmarks && <BookmarkToggle runId={runId} itemId={it.id} mark={mark} />;
  // 発言の操作（DEC-20261223-message-action-bar）：コピー・分岐・ブックマークを、同じ形のボタンで右上に横に並べる（常に見せる印が右端に来る順）。画像だけの依頼にはコピーする文がない
  const actions = (copyLabel: string) =>
    (it.text || markButton || onFork) && (
      <div className="msg-actions">
        {it.text && <CopyButton action text={() => it.text ?? ""} label={copyLabel} />}
        {onFork && (
          <button type="button" className="iconbtn msg-act" title={tr("ここから分岐", "Branch from here")} aria-label={tr("ここから分岐", "Branch from here")} onClick={() => onFork(it.id)}>
            <Icon name="fork-line" size={14} />
          </button>
        )}
        {markButton}
      </div>
    );
  const details = useRef<HTMLDetailsElement>(null);
  useLayoutEffect(() => {
    if (reveal && details.current) details.current.open = true;
  }, [reveal]);
  switch (it.kind) {
    case "user":
      return (
        <div className={`msg msg-user${mark ? " msg-marked" : ""}`} data-find-id={it.id}>
          <span className="msg-mark" aria-hidden="true">
            ❯
          </span>
          <div className="msg-body">
            <UserText text={it.text ?? ""} reveal={reveal} onResize={onResize} />
            {it.images && it.images.length > 0 && <MsgImages runId={runId} itemId={it.id} images={it.images} />}
          </div>
          {/* この依頼で増えたコンテキストの量（DEC-20261210-context-size-breakdown） */}
          {growth && (
            <span className={`msg-grow msg-grow-${heavyLevel(growth.delta)}`} title={tr(`この依頼から次の依頼までに、会話の量（コンテキスト）が ${fmtTokens(growth.delta)} 増えました（応答ごとの実測の差）${growth.compacted ? "。途中で圧縮したので、圧縮の後から数えています" : ""}`, `The conversation (context) grew by ${fmtTokens(growth.delta)} from this request to the next (difference between per-response measurements)${growth.compacted ? ". It was compacted midway, so this counts from after the compaction" : ""}`)}>
              +{fmtTokens(growth.delta)}
            </span>
          )}
          {actions(tr("依頼をコピー", "Copy request"))}
        </div>
      );
    case "assistant":
      return (
        <div className={`msg msg-assistant${mark ? " msg-marked" : ""}`} data-find-id={it.id} {...cmtAttrs({ kind: "reply", key: it.id, label: it.ts ? fmtTime(it.ts) : "" })}>
          <Markdown text={it.text ?? ""} codeLink={codeLink} sourceLines={0} foldHeadings revealKey={reveal} />
          {/* コピーするのは返答の全文（Markdown の原文。DEC-20261215-copy-reply） */}
          {actions(tr("返答をコピー", "Copy reply"))}
        </div>
      );
    case "thinking":
      return (
        <details className="msg-thinking" data-find-id={it.id} ref={details}>
          <summary>{tr("思考", "Thinking")}</summary>
          <div className="msg-text">{it.text}</div>
        </details>
      );
    case "system":
      // スラッシュコマンド・スキルを呼んだ行（DEC-20261210-show-subagents-and-background）
      if (it.cmd) return <CmdLine id={it.id} cmd={it.cmd} text={it.text ?? ""} kind={it.skill ? "skill" : null} />;
      return (
        <div className="chat-sys" data-find-id={it.id}>
          -- {it.text} --
        </div>
      );
    case "tool":
      if (!it.tool) return null;
      if (it.tool.agent) return <AgentCard id={it.id} t={it.tool} ts={it.ts} pending={pendingTool} reveal={reveal} />;
      if (it.tool.name === "Skill") return <SkillCard id={it.id} t={it.tool} pending={pendingTool} />;
      return <ToolCard id={it.id} t={it.tool} pending={pendingTool} reveal={reveal} />;
  }
}

/** ユーザーの発言。先頭の添付ファイルの指名（DEC-20261205-chat-file-attachments）は、長いパスの代わりにファイル名の札で出す。長い文は先頭だけ出して閉じておく（DEC-20261223-collapse-long-requests） */
function UserText({ text, reveal, onResize }: { text: string; reveal: number; onResize?: () => void }) {
  const { files, rest } = useMemo(() => splitAttachmentMentions(text), [text]);
  const fold = useMemo(() => foldLongText(rest), [rest]);
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const shown = useRef(open);
  useLayoutEffect(() => {
    if (reveal) setOpen(true);
  }, [reveal]);
  useLayoutEffect(() => {
    if (shown.current === open) return;
    shown.current = open;
    // 下の方まで読んでから閉じても、その依頼が見えるところに留める
    if (!open) btn.current?.closest(".msg")?.scrollIntoView({ block: "nearest" });
    onResize?.();
  }, [open, onResize]);
  if (!text) return null;
  return (
    <>
      {files.length > 0 && (
        <div className="msg-files">
          {files.map((n, i) => (
            <span key={i} className="msg-file" title={tr("添付したファイル", "Attached file")}>
              {n}
            </span>
          ))}
        </div>
      )}
      {rest && <div className={`msg-text${fold && !open ? " msg-text-folded" : ""}`}>{fold && !open ? fold.head : rest}</div>}
      {fold && (
        <button ref={btn} type="button" className="msg-fold-btn" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? tr("▾ たたむ", "▾ Collapse") : tr(`▸ 全文を開く（${rest.length.toLocaleString()}文字）`, `▸ Show all (${rest.length.toLocaleString()} characters)`)}
        </button>
      )}
    </>
  );
}
