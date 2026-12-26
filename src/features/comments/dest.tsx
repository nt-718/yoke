// コメント（DEC-20261204-markdown-comments）の送り先のセッション：ファイル表示と差分（DEC-20261223-diff-line-comments）で使う。
import { useEffect, useMemo, useState } from "react";
import { call } from "../../shared/api/ipc";
import { sessionLabel } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { Button, Icon } from "../../shared/ui";
import { useQuery } from "../../shared/api/useQuery";
import * as L from "../workspace/layout";
import { openRunInWorkspace, useWorkspace } from "../workspace/store";
import type { CommentKind, CommentSource } from "./model";
import { runBox, useComments } from "./store";

export interface CommentDest {
  runId: string | null;
  options: { runId: string; label: string }[];
  /** この文書に付けて、まだ送っていないコメントの数 */
  count: number;
  source: CommentSource;
  choose: (runId: string) => void;
}

/**
 * 送り先：その場所を開いたセッション（run: の場所）→ 今のタブのセッション → ほかのワークスペースのセッション → 稼働中のほかのセッション。
 * コメントがあるうちは、それを入れたセッションを送り先に保つ（そのセッションが終わったら次の候補へ移す）。
 * here：送り先のセッション自身の場所で開いたときの名前（相対パス）、elsewhere：それ以外（フルパス）。
 */
export function useCommentDest({ target, kind, key, here, elsewhere, enabled }: { target: string; kind: CommentKind; key: string; here: string; elsewhere: string; enabled: boolean }): CommentDest {
  const live = useQuery(["runs", "sessions"], () => (enabled ? call<any[]>("session_list", { filter: { liveOnly: true } }) : Promise.resolve([])), [enabled]);
  const ws = useWorkspace((s) => s.ws);
  const boxes = useComments((s) => s.boxes);
  const move = useComments((s) => s.move);
  const [pick, setPick] = useState<string | null>(null);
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
  const label = runId && target === `run:${runId}` ? here : elsewhere;
  useEffect(() => {
    if (holder && runId && holder !== runId) move(runBox(holder), runBox(runId), key, label);
  }, [holder, runId, key, label, move]);
  const count = runId ? (boxes[runBox(runId)] ?? []).filter((c) => c.source.key === key).length : 0;
  return { runId, options, count, source: { kind, key, label }, choose: setPick };
}

/** コメントの件数・送り先・［開く］。まだ送っていないコメントがあるときだけ出す */
export function CommentDestBar({ dest }: { dest: CommentDest }) {
  if (dest.count === 0 || !dest.runId) return null;
  const runId = dest.runId;
  return (
    <span className="row small cmt-dest-wrap" title={tr("コメントは送り先の入力欄にあります", "The comments are in the destination's message box")}>
      <Icon name="comment" size={12} />
      {dest.count}
      {dest.options.length > 1 ? (
        <select className="cmt-dest" value={runId} aria-label={tr("送り先", "Send to")} onChange={(e) => dest.choose(e.target.value)}>
          {dest.options.map((o) => (
            <option key={o.runId} value={o.runId}>
              {o.label}
            </option>
          ))}
        </select>
      ) : (
        <span className="ellipsis cmt-dest">{dest.options[0]?.label}</span>
      )}
      <Button size="sm" variant="ghost" icon="jump" title={tr("送り先のセッションを開く", "Open the session to send to")} onClick={() => openRunInWorkspace(runId)} />
    </span>
  );
}
