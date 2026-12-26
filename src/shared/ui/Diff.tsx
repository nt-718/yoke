import { tr } from "../i18n";
import { type ReactNode } from "react";
import { fmtNum } from "../format";

/** unified diff文字列の表示（HTMLとして実行しない）。lineNumbers：行に番号の属性を付ける（コメントを付けるため。DEC-20261223-diff-line-comments） */
export function UnifiedDiff({ text, truncated, binary, tooLarge, hunkTools, lineNumbers }: { text: string; truncated?: boolean; binary?: boolean; tooLarge?: boolean; hunkTools?: (index: number) => ReactNode; lineNumbers?: boolean }) {
  if (binary) return <div className="diff-note">{tr("バイナリ", "Binary")}</div>;
  if (tooLarge) return <div className="diff-note">{tr("大きすぎるため省略", "Omitted (too large)")}</div>;
  if (!text) return <div className="diff-note">{tr("差分なし", "No changes")}</div>;
  const lines = text.split("\n");
  let oldNo = 0;
  let newNo = 0;
  let hunk = -1;
  let header = true;
  // 位置を読めた塊だけ、行の番号を信じる（マージの差分 @@@ は読めない）
  let known = false;
  return (
    <div className="diff">
      {lines.map((l, i) => {
        let cls = "ctx";
        let o = "";
        let n = "";
        let tools: ReactNode = null;
        if (l.startsWith("diff ")) header = true;
        if (l.startsWith("@@")) {
          header = false;
          hunk += 1;
          tools = hunkTools?.(hunk) ?? null;
          const m = /@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(l);
          known = m !== null;
          if (m) {
            oldNo = Number(m[1]);
            newNo = Number(m[2]);
          }
          cls = "hunk";
        } else if (header) {
          // ファイル名・索引の行はすぐ上の見出しと重なるので出さない。名前や権限の変更など、ほかの情報は残す
          if (/^(diff |index |--- |\+\+\+ )/.test(l)) return null;
          cls = "meta";
        } else if (l.startsWith("\\")) {
          // 「\ No newline at end of file」はファイルの行ではない（数えると次の行の番号がずれる）
          cls = "meta";
        } else if (l.startsWith("+")) {
          cls = "add";
          n = String(newNo++);
        } else if (l.startsWith("-")) {
          cls = "del";
          o = String(oldNo++);
        } else if (l.length > 0 || i < lines.length - 1) {
          o = String(oldNo++);
          n = String(newNo++);
        }
        const line = lineNumbers && known && (n || o) ? { "data-l0": n || o, "data-l1": n || o, ...(n ? {} : { "data-side": "old" }) } : {};
        return (
          <div key={i} className={`dl dl-${cls}`} {...line}>
            <span className="ln">{o}</span>
            <span className="ln">{n}</span>
            <span className="dt">{l || " "}</span>
            {tools && <span className="dl-tools">{tools}</span>}
          </div>
        );
      })}
      {truncated && <div className="diff-note">{tr("以下省略", "Truncated")}</div>}
    </div>
  );
}

/** ドメイン側で計算した行差分（LineDiff）の表示。 */
export function LineDiffView({ diff }: { diff: any }) {
  if (!diff) return null;
  return (
    <div className="diff">
      <div className="diff-summary">
        +{fmtNum(diff.additions)} / −{fmtNum(diff.deletions)}
      </div>
      {diff.lines.map((l: any, i: number) => (
        <div key={i} className={`dl dl-${l.tag === "+" ? "add" : l.tag === "-" ? "del" : "ctx"}`}>
          <span className="ln">{l.oldNo ?? ""}</span>
          <span className="ln">{l.newNo ?? ""}</span>
          <span className="dt">
            {l.tag}
            {l.text || " "}
          </span>
        </div>
      ))}
      {diff.truncated && <div className="diff-note">{tr("以下省略", "Truncated")}</div>}
    </div>
  );
}
