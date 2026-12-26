// スマホの会話の並び（DEC-20261224-phone-remote）。まとめ方・見出しは Mac のチャットと同じ規則（toolGroups・longText）を使う。
// 中身はCLI・モデル由来の信頼しない文字列なので、文字か Markdown（HTMLは解釈しない）としてだけ表示する。
import { memo, useMemo } from "react";
import { tr } from "../shared/i18n";
import { fmtTime } from "../shared/format";
import { Markdown } from "../shared/ui";
import { foldLongText } from "../features/sessions/chat/longText";
import { groupHeadline, groupItems, summarize, toolHeadline, type GroupableItem } from "../features/sessions/chat/toolGroups";

export type PhoneItem = GroupableItem & { ts: string | null; images?: unknown[]; cmd?: string | null };

export const ChatLog = memo(function ChatLog({ items }: { items: PhoneItem[] }) {
  const entries = useMemo(() => groupItems(items), [items]);
  return (
    <div className="mb-log">
      {entries.map((e) =>
        e.kind === "group" ? (
          <details key={e.id} className="mb-tool">
            <summary>
              <GroupTitle items={e.items.map((x) => x.item)} />
            </summary>
            {e.items.map((x) => (
              <Item key={x.item.id} it={x.item} />
            ))}
          </details>
        ) : (
          <Item key={e.item.id} it={e.item} />
        ),
      )}
    </div>
  );
});

function GroupTitle({ items }: { items: PhoneItem[] }) {
  const s = summarize(items);
  return (
    <>
      <span className="grow">{groupHeadline(items)}</span>
      {s.errors > 0 && <span className="mb-err">{tr(`失敗 ${s.errors}`, `${s.errors} failed`)}</span>}
      <span className="dim small">{s.names.reduce((n, x) => n + x.count, 0)}</span>
    </>
  );
}

function Item({ it }: { it: PhoneItem }) {
  if (it.kind === "user") {
    const text = it.text ?? "";
    const fold = foldLongText(text);
    const pics = it.images?.length ?? 0;
    return (
      <div className="mb-user">
        <div className="dim small">{fmtTime(it.ts)}</div>
        {fold ? (
          <details>
            <summary>{fold.head}…</summary>
            {fold.rest}
          </details>
        ) : (
          text
        )}
        {pics > 0 && <div className="dim small">{tr(`画像 ${pics}枚（Mac で見られます）`, `${pics} image(s) (view on your Mac)`)}</div>}
      </div>
    );
  }
  if (it.kind === "assistant") return <Markdown text={it.text ?? ""} />;
  if (it.kind === "thinking") {
    return (
      <details className="mb-tool">
        <summary className="dim">{tr("思考", "Thinking")}</summary>
        <pre className="tool-io">{it.text}</pre>
      </details>
    );
  }
  if (it.kind === "tool" && it.tool) {
    const t = it.tool;
    return (
      <details className="mb-tool">
        <summary>
          <span className="grow">
            <span className="dim">{t.name}</span> {toolHeadline(t)}
          </span>
          {t.isError ? <span className="mb-err">{tr("失敗", "Failed")}</span> : !t.done && <span className="dim small">{tr("実行中", "Running")}</span>}
        </summary>
        {t.input && <pre className="tool-io">{t.input}</pre>}
        {t.diff && (
          <pre className="tool-io">
            {t.diff.map((l, i) => {
              const tag = (l as { tag?: string }).tag ?? " ";
              return (
                <span key={i} className={tag === "+" ? "mb-add" : tag === "-" ? "mb-del" : undefined}>{`${tag}${l.text}\n`}</span>
              );
            })}
          </pre>
        )}
        {t.output && <pre className={`tool-io${t.isError ? " tool-out-err" : ""}`}>{t.output}</pre>}
      </details>
    );
  }
  return <div className="mb-sys dim small">{it.text}</div>;
}
