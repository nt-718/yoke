// 工程を任せるときの設定（DEC-20261226-task-orchestration）：確かめ方・担当・成果物・省略できるか。ふつうの起動では使わない。
import { tr } from "../../../shared/i18n";
import { Button } from "../../../shared/ui";
import type { PGate, PStep } from "./model";

const kinds = (): [PGate["kind"], string][] => [
  ["check", tr("yoke が検査する", "Checked by yoke")],
  ["review", tr("別の担当が確かめる", "Checked by another worker")],
  ["approval", tr("自分が決める", "I decide")],
];

const formats = (): [string, string][] => [
  ["exists", tr("空でない", "Not empty")],
  ["json", "JSON"],
  ["csv", "CSV"],
  ["markdown_table", tr("Markdown の表", "Markdown table")],
  ["columns", tr("表に列がある", "Table has columns")],
];

function checkOf(v: string, columns: string[]): PGate["check"] {
  if (v === "exists") return { type: "exists" };
  if (v === "columns") return { type: "columns", columns };
  return { type: "format", format: v };
}

export function StepManaged({ s, first, agents, onChange }: { s: PStep; first: boolean; agents: any[]; onChange: (patch: Partial<PStep>) => void }) {
  // 前の版の書きかけには、この項目がない
  const gates = s.gates ?? [];
  const setGate = (i: number, patch: Partial<PGate>) => onChange({ gates: gates.map((g, j) => (j === i ? { ...g, ...patch } : g)) });
  return (
    <details className="advanced playbook-step-managed">
      <summary title={tr("「任せる」で始めたときだけ使います", "Used only when you hand the work off")}>
        {tr("任せるときの設定", "When handed off")} {gates.length > 0 && <span className="dim">{tr(`確かめ方 ${gates.length}`, `Checks ${gates.length}`)}</span>}
      </summary>
      <div className="playbook-step-fields">
        <span className="dim small">{tr("成果物", "Output")}</span>
        <input value={s.output ?? ""} placeholder={tr("例：比較表", "e.g. comparison table")} onChange={(e) => onChange({ output: e.target.value })} aria-label={tr("成果物", "Output")} />
        <span className="dim small">{tr("担当", "Worker")}</span>
        <select value={s.profileId ?? ""} onChange={(e) => onChange({ profileId: e.target.value })} aria-label={tr("担当", "Worker")}>
          <option value="">{tr("まとめ役と同じ", "Same as the lead")}</option>
          {agents.map((a) => (
            <option key={a.id} value={a.id}>
              {a.name}
            </option>
          ))}
          {s.profileId && !agents.some((a) => a.id === s.profileId) && <option value={s.profileId}>{tr("（見つかりません）", "(not found)")}</option>}
        </select>
        <span className="dim small">{tr("確かめ方", "Checks")}</span>
        <div className="col">
          {gates.map((g, i) => {
            const columns = g.check?.type === "columns" ? g.check.columns : [];
            return (
              <div key={i} className="row playbook-gate">
                <select value={g.kind} aria-label={tr("確かめ方の種類", "Kind of check")} onChange={(e) => setGate(i, { kind: e.target.value as PGate["kind"], check: e.target.value === "check" ? { type: "exists" } : null })}>
                  {kinds().map(([k, label]) => (
                    <option key={k} value={k} disabled={k === "review" && first}>
                      {label}
                    </option>
                  ))}
                </select>
                {g.kind === "check" ? (
                  <>
                    <select value={g.check?.type === "format" ? g.check.format : (g.check?.type ?? "exists")} aria-label={tr("検査", "Check")} onChange={(e) => setGate(i, { check: checkOf(e.target.value, columns) })}>
                      {formats().map(([k, label]) => (
                        <option key={k} value={k}>
                          {label}
                        </option>
                      ))}
                    </select>
                    {g.check?.type === "columns" && (
                      <input className="grow" value={columns.join(",")} placeholder={tr("項目,価格,出典", "Item,Price,Source")} aria-label={tr("必要な列", "Required columns")} onChange={(e) => setGate(i, { check: { type: "columns", columns: e.target.value.split(/[,、]/).map((c) => c.trimStart()) } })} />
                    )}
                  </>
                ) : (
                  <input className="grow" value={g.text} placeholder={tr("見るところ", "What to look at")} aria-label={tr("見るところ", "What to look at")} onChange={(e) => setGate(i, { text: e.target.value })} />
                )}
                <Button size="sm" variant="ghost" title={tr("外す", "Remove")} onClick={() => onChange({ gates: gates.filter((_, j) => j !== i) })}>
                  ×
                </Button>
              </div>
            );
          })}
          <div>
            <Button size="sm" icon="plus" disabled={gates.length >= 10} onClick={() => onChange({ gates: [...gates, { id: "", kind: "check", text: "", check: { type: "exists" } }] })}>
              {tr("確かめ方を足す", "Add check")}
            </Button>
          </div>
        </div>
      </div>
      <label className="toggle small">
        <input type="checkbox" checked={!!s.optional} onChange={(e) => onChange({ optional: e.target.checked })} /> {tr("省略できる", "Can be skipped")}
      </label>
    </details>
  );
}
