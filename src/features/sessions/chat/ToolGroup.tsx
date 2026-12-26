import { useLayoutEffect, useMemo, useState, type ReactNode } from "react";
import { plural, tr } from "../../../shared/i18n";
import { groupHeadline, summarize, type ChatEntry } from "./toolGroups";
import { type Item } from "./model";

/** まとめた表示を描く。activeTail：最後のまとまりがいま動いている（開いておく） */
export function renderEntries(entries: ChatEntry<Item>[], revealed: Record<string, number>, activeTail: boolean, render: (it: Item, index: number) => ReactNode): ReactNode {
  return entries.map((e, k) => {
    if (e.kind === "item") return render(e.item, e.index);
    // 中の項目を検索・トレイから開いたら、まとまりも開く
    const reveal = e.items.reduce((n, x) => n + (revealed[x.item.id] ?? 0), 0);
    return (
      <ToolGroup key={e.id} items={e.items.map((x) => x.item)} active={activeTail && k === entries.length - 1} reveal={reveal}>
        {e.items.map((x) => render(x.item, x.index))}
      </ToolGroup>
    );
  });
}

/** 続けて呼んだツールのまとまり（DEC-20261215-group-tool-calls）。閉じていれば「✓ Bash 4・Read 1」の1行 */
function ToolGroup({ items, active, reveal, children }: { items: Item[]; active: boolean; reveal: number; children: ReactNode }) {
  const s = useMemo(() => summarize(items), [items]);
  const head = useMemo(() => groupHeadline(items), [items]);
  // 押して開閉したら、その後は自動で開閉しない
  const [userOpen, setUserOpen] = useState<boolean | null>(null);
  useLayoutEffect(() => {
    if (reveal) setUserOpen(true);
  }, [reveal]);
  const open = userOpen ?? (active || s.unfinished);
  const total = s.names.reduce((n, x) => n + x.count, 0);
  const state = s.unfinished ? "running" : "ok";
  return (
    <div className={`tool-group${open ? " open" : ""}`}>
      <button
        className="tool-head tool-group-head"
        aria-expanded={open}
        onClick={() => setUserOpen(!open)}
        title={open ? tr("ツールの呼出をたたむ", "Collapse the tool calls") : tr(`ツールの呼出 ${total} 件を開く`, `Expand ${plural(total, "tool call")}`)}
      >
        <span className={`tool-mark tool-group-mark-${state}`} aria-label={state === "running" ? tr("実行中", "Running") : tr("完了", "Done")}>
          {state === "running" ? "…" : "✓"}
        </span>
        {/* 見出しは中の呼出の目的（なければ最初の呼出の動作）。ツールの名前と回数は右に小さく（DEC-20261218-tool-card-headings） */}
        {head && (
          <span className="tool-title tool-group-title ellipsis" title={head}>
            {head}
          </span>
        )}
        <span className={`tool-group-names ellipsis${head ? " dim" : ""}`}>
          {s.names.map((x, i) => (
            <span key={x.name}>
              {i > 0 && <span className="tool-group-sep">{tr("・", " · ")}</span>}
              <span className="tool-name">{x.name}</span>
              {x.count > 1 && <span className="tool-group-count"> {x.count}</span>}
            </span>
          ))}
        </span>
        {s.errors > 0 && (
          <span className="tool-group-err" title={tr(`エラー ${s.errors} 件`, `${plural(s.errors, "error")}`)}>
            ✗{s.errors}
          </span>
        )}
        {s.additions + s.deletions > 0 && (
          <span className="tool-stat">
            <span className="tool-add">+{s.additions}</span> <span className="tool-del">−{s.deletions}</span>
          </span>
        )}
        <span className="tool-caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
      </button>
      <div className="tool-group-body" hidden={!open}>
        {children}
      </div>
    </div>
  );
}
