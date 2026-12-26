// 起動前の文脈の見積もり（DEC-20261205-context-estimate-and-measure）。CLI が自分で読む指示ファイルと、yoke が足す指示の概算トークン。
// CLI 本体の指示・ツールの定義は数えない（外から数えられない）。前回の実測があれば並べる。
import { fmtTokens } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { Pill } from "../../shared/ui";

export type ContextSource = {
  kind: string;
  label: string;
  path: string | null;
  chars: number;
  tokens: number;
  load: "start" | "conditional" | "skipped";
  note: string | null;
  scope: string | null;
};

export type ContextEstimateData = {
  cliContext: string;
  sources: ContextSource[];
  startTokens: number;
  conditionalTokens: number;
  skippedTokens: number;
  missingImports: { from: string; target: string }[];
  measured: { runId: string; tokens: number; at: string; taskTitle: string } | null;
  notes: string[];
};

export const approx = (n: number | null | undefined) => tr(`約${fmtTokens(n ?? 0)}`, `~${fmtTokens(n ?? 0)}`);

/** 影響する範囲の印。リポジトリの中は出さない */
export function scopeLabel(scope: string | null): string | null {
  switch (scope) {
    case "everywhere":
      return tr("全プロジェクト", "All projects");
    case "parent":
      return tr("親フォルダ", "Parent folder");
    case "yoke":
      return "yoke";
    default:
      return null;
  }
}

function Rows({ rows }: { rows: ContextSource[] }) {
  return (
    <table className="tbl ctx-tbl">
      <tbody>
        {rows.map((s, i) => {
          const scope = scopeLabel(s.scope);
          return (
            <tr key={i}>
              <td className="fill">
                <div className={`ellipsis ${s.path ? "mono small" : ""}`} title={s.path ?? s.label}>
                  {s.label}
                </div>
                {s.note && <div className="dim small ellipsis" title={s.note}>{s.note}</div>}
              </td>
              <td>{scope && <Pill tone={s.scope === "everywhere" ? "amber" : "muted"}>{scope}</Pill>}</td>
              <td className="num small" title={tr(`${s.chars}文字`, `${s.chars} characters`)}>
                {fmtTokens(s.tokens)}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

/** 起動確認の「文脈」。閉じた状態でも合計と前回の実測が見える */
export function ContextEstimate({ c }: { c: ContextEstimateData | null | undefined }) {
  if (!c) return null;
  const by = (load: ContextSource["load"]) => [...c.sources.filter((s) => s.load === load)].sort((a, b) => b.tokens - a.tokens);
  const start = by("start");
  const cond = by("conditional");
  const skipped = by("skipped");
  return (
    <details className="advanced ctx-est">
      <summary>
        {tr("文脈", "Context")} <b>{approx(c.startTokens)}</b>
        <span className="dim small">{tr("＋CLI本体", " + the CLI itself")}</span>
        {c.measured && (
          <span className="dim small" title={tr(`${c.measured.taskTitle}（${c.measured.at}）`, `${c.measured.taskTitle} (${c.measured.at})`)}>
            {tr(` · 前回の実測 ${fmtTokens(c.measured.tokens)}`, ` · last measured ${fmtTokens(c.measured.tokens)}`)}
          </span>
        )}
      </summary>
      {start.length > 0 ? <Rows rows={start} /> : <div className="dim small">{tr("CLI が読む指示ファイルはありません", "The CLI reads no instruction files")}</div>}
      {cond.length > 0 && (
        <>
          <h4 className="ctx-h">
            {tr("条件つき", "Conditional")} <span className="dim">{approx(c.conditionalTokens)}</span>
          </h4>
          <Rows rows={cond} />
        </>
      )}
      {skipped.length > 0 && (
        <>
          <h4 className="ctx-h">
            {tr("読み込まない", "Not loaded")} <span className="dim">{approx(c.skippedTokens)}</span>
          </h4>
          <Rows rows={skipped} />
        </>
      )}
      {c.missingImports.map((m, i) => (
        <div key={i} className="notice notice-amber small">
          {tr(`見つからない取り込み: @${m.target}（${m.from}）`, `Import not found: @${m.target} (${m.from})`)}
        </div>
      ))}
      {c.notes.map((n, i) => (
        <div key={i} className="dim small">
          {n}
        </div>
      ))}
      <div className="dim small">{tr("指示ファイルの見直しは、プロジェクトの「文脈」タブでできます", "Review the instruction files in the project's Context tab")}</div>
    </details>
  );
}
