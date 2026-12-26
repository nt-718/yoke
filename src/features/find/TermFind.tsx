// 端末の検索（DEC-20261201-chat-terminal-search）。画面を入れ替えて描くTUI（代替画面）では、見えている範囲だけを探せる。
import { useEffect, useState } from "react";
import * as reg from "../terminal/registry";
import { buildPattern, MATCH_LIMIT } from "./match";
import { FindBar, type FindResult } from "./FindBar";
import { closeFind, useFind } from "./store";

const NONE: FindResult = { index: -1, count: 0, limited: false };

export function TermFind({ runId }: { runId: string }) {
  const { query, caseSensitive, regex } = useFind();
  const [result, setResult] = useState<FindResult>(NONE);
  const opts = { caseSensitive, regex };
  const pattern = buildPattern(query, opts);
  const invalid = query !== "" && !pattern;
  useEffect(() => reg.onSearchResults(runId, (index, count) => setResult({ index, count, limited: count >= MATCH_LIMIT })), [runId]);
  useEffect(() => {
    // 語・指定を変えたら、新しい出力（下）から遡って探す
    reg.endSearch(runId);
    setResult(NONE);
    if (query && !invalid) reg.search(runId, query, { caseSensitive, regex }, -1, true);
  }, [runId, query, caseSensitive, regex, invalid]);
  useEffect(() => () => reg.endSearch(runId), [runId]);
  return <FindBar result={result} invalid={invalid} onStep={(dir) => query && !invalid && reg.search(runId, query, opts, dir, false)} onClose={() => closeFind(() => reg.focus(runId))} />;
}
