import { useLayoutEffect, useState } from "react";
import { CopyButton } from "../../../shared/ui";
import { tr } from "../../../shared/i18n";
import { toolHeadline } from "./toolGroups";
import { bgBadgeLabel, bgStateOf, heavyLevel, type Background } from "../activity/agentsView";
import { fmtTokens } from "../../../shared/format";
import { type DiffLine, type ToolCall } from "./model";

const EDIT_TOOLS = new Set(["Edit", "MultiEdit", "Write", "NotebookEdit", "apply_patch"]);

export function ToolCard({ id, t, pending, reveal }: { id: string; t: ToolCall; pending: boolean; reveal: number }) {
  const diffLines = t.diff?.length ?? 0;
  // 小さな編集と TODO は開いておく（Cursor と同じく、変更内容がすぐ見えるように）
  const [open, setOpen] = useState(() => (EDIT_TOOLS.has(t.name) && diffLines > 0 && diffLines <= 40) || t.name === "TodoWrite");
  useLayoutEffect(() => {
    if (reveal) setOpen(true);
  }, [reveal]);
  const state = !t.done ? (pending ? "pending" : "running") : t.isError ? "error" : "ok";
  const mark = { ok: "✓", error: "✗", running: "…", pending: "!" }[state];
  const body = t.input || t.output || diffLines > 0;
  return (
    <div className={`tool tool-${state}`} data-find-id={id}>
      <button className="tool-head" onClick={() => body && setOpen(!open)} aria-expanded={body ? open : undefined} disabled={!body}>
        <span className="tool-mark" aria-label={{ ok: tr("完了", "Done"), error: tr("エラー", "Error"), running: tr("実行中", "Running"), pending: tr("承認待ち", "Needs approval") }[state]}>
          {mark}
        </span>
        <span className="tool-name">{t.name}</span>
        {/* 見出しは目的の1行（なければ先頭の cd を省いた要約）。元のコマンドはホバーと開いた中に出す（DEC-20261215-group-tool-calls） */}
        <span className="tool-title ellipsis" title={t.title}>
          {toolHeadline(t)}
        </span>
        {diffLines > 0 && (
          <span className="tool-stat">
            <span className="tool-add">+{t.additions}</span> <span className="tool-del">−{t.deletions}</span>
          </span>
        )}
        {t.background && <BgBadge bg={t.background} />}
        {heavyLevel(t.outTokens) !== "none" && (
          <span className={`tool-heavy tool-heavy-${heavyLevel(t.outTokens)}`} title={tr(`結果が約${fmtTokens(t.outTokens)}トークンあり、そのまま会話（コンテキスト）に入りました（文字数からの概算）`, `The result is about ${fmtTokens(t.outTokens)} tokens and went into the conversation (context) as is (estimated from characters)`)}>
            ≈{fmtTokens(t.outTokens)}
          </span>
        )}
        {body && (
          <span className="tool-caret" aria-hidden="true">
            {open ? "▾" : "▸"}
          </span>
        )}
      </button>
      {pending && (
        <div className="tool-wait">{tr("承認待ち", "Needs approval")}</div>
      )}
      {open && body && (
        <div className="tool-body">
          {/* 入力・出力はコピーできる（DEC-20261205-copy-chat-code）。コマンドは先頭の「$ 」を除く */}
          {t.input && t.name !== "TodoWrite" && (
            <div className="code-wrap">
              <pre className="tool-io">{t.name === "Bash" || t.name === "shell" ? `$ ${t.input}` : t.input}</pre>
              <CopyButton text={() => t.input ?? ""} label={t.name === "Bash" || t.name === "shell" ? tr("コマンドをコピー", "Copy command") : tr("入力をコピー", "Copy input")} />
            </div>
          )}
          {t.name === "TodoWrite" && t.input && <TodoList text={t.input} />}
          {diffLines > 0 && <DiffLines lines={t.diff!} />}
          {t.output && (
            <div className="code-wrap">
              <pre className={`tool-io tool-out ${t.isError ? "tool-out-err" : ""}`}>{t.output}</pre>
              <CopyButton text={() => t.output ?? ""} label={tr("出力をコピー", "Copy output")} />
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/** バックグラウンドで動かしたコマンドの状態（終わりの知らせが届くまで実行中。DEC-20261210-show-subagents-and-background・DEC-20261212-background-work-wording） */
function BgBadge({ bg }: { bg: Background }) {
  const state = bgStateOf(bg.status);
  const label = bgBadgeLabel(state);
  return (
    <span className={`agent-bg${state === "running" ? " agent-bg-live" : ""}`} title={bg.summary ?? label}>
      {label}
    </span>
  );
}

function TodoList({ text }: { text: string }) {
  return (
    <ul className="todo">
      {text.split("\n").map((l, i) => {
        const state = l.startsWith("[x]") ? "done" : l.startsWith("[-]") ? "doing" : "todo";
        return (
          <li key={i} className={`todo-${state}`}>
            <span className="todo-mark" aria-hidden="true">
              {l.slice(0, 3)}
            </span>
            {l.slice(4)}
          </li>
        );
      })}
    </ul>
  );
}

function DiffLines({ lines }: { lines: DiffLine[] }) {
  return (
    <div className="diff tool-diff">
      {lines.map((l, i) => (
        <div key={i} className={`dl dl-${l.tag === "+" ? "add" : l.tag === "-" ? "del" : l.tag === "@" ? "hunk" : "ctx"}`}>
          <span className="ln">{l.oldNo ?? ""}</span>
          <span className="ln">{l.newNo ?? ""}</span>
          <span className="dt">
            {l.tag === "@" ? l.text : `${l.tag}${l.text || " "}`}
          </span>
        </div>
      ))}
    </div>
  );
}
