// S04 Usage：期間別の入力/出力/キャッシュ、CLI別・モデル別・プロジェクト別。アカウント履歴は別系列。
import { useEffect, useRef, useState } from "react";
import { call } from "../../shared/api/ipc";
import { toastError } from "../../shared/notify";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { Card, ErrorBox, Hint, Loading, Pill, StackedBars, Button } from "../../shared/ui";
import { PageHead } from "../../app/window/PageHead";
import { ADAPTER, addDays, fmtNum, fmtTokens, fmtUsd, sessionName, tokenTotal } from "../../shared/format";
import { DailyChart, QuotaList } from "../dashboard/Dashboard";
import { tr } from "../../shared/i18n";
import { useToday } from "../../shared/today";

export function Usage() {
  const navigate = useUi((s) => s.navigate);
  const toast = useUi((s) => s.toast);
  // 既定の期間は設定のタイムゾーンの日付で決める（DEC-20261212-today-by-timezone）。日付を選び直すまでは、設定の読み込み・変更に合わせて既定を直す
  const today = useToday();
  const [from, setFrom] = useState(addDays(today, -6));
  const [to, setTo] = useState(today);
  const picked = useRef(false);
  useEffect(() => {
    if (picked.current) return;
    setFrom(addDays(today, -6));
    setTo(today);
  }, [today]);
  const [projectId, setProjectId] = useState("");
  const [adapter, setAdapter] = useState("");
  const [model, setModel] = useState("");
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  const q = useQuery(
    ["usage", "runs", "quota"],
    () => call<any>("usage_query", { request: { range: { from, to }, filters: { projectId: projectId || null, adapter: adapter || null, model: model || null } } }),
    [from, to, projectId, adapter, model],
  );
  const quotas = useQuery(["quota", "usage"], () => call<any[]>("quota_list"), []);
  const d = q.data;
  const sessionCost = (d?.runs ?? []).some((r: any) => r.usage?.costUsd !== null && r.usage?.costUsd !== undefined);
  return (
    <div className="content">
      <PageHead>
        <h1 className="sr-only">{tr("使用量", "Usage")}</h1>
        <input type="date" value={from} max={to} onChange={(e) => {
            picked.current = true;
            setFrom(e.target.value);
          }} style={{ width: 150 }} aria-label={tr("開始日", "Start date")} />
        <span className="dim">{tr("〜", "–")}</span>
        <input type="date" value={to} min={from} onChange={(e) => {
            picked.current = true;
            setTo(e.target.value);
          }} style={{ width: 150 }} aria-label={tr("終了日", "End date")} />
        <select value={projectId} onChange={(e) => setProjectId(e.target.value)} style={{ width: 170 }} aria-label={tr("プロジェクト", "Project")}>
          <option value="">{tr("すべてのプロジェクト", "All projects")}</option>
          {(projects.data ?? []).map((p) => (
            <option key={p.id} value={p.id}>
              {p.displayName}
            </option>
          ))}
        </select>
        <select value={adapter} onChange={(e) => setAdapter(e.target.value)} style={{ width: 130 }} aria-label="CLI">
          <option value="">{tr("すべてのCLI", "All CLIs")}</option>
          <option value="claude_code">Claude Code</option>
          <option value="codex">Codex</option>
        </select>
        <select value={model} onChange={(e) => setModel(e.target.value)} style={{ width: 170 }} aria-label={tr("モデル", "Model")}>
          <option value="">{tr("すべてのモデル", "All models")}</option>
          {(d?.models ?? []).map((m: string) => (
            <option key={m} value={m}>
              {m}
            </option>
          ))}
        </select>
      </PageHead>
      <ErrorBox error={q.error} onRetry={q.reload} />
      {!d && q.loading && <Loading />}
      {d && (
        <>
          <div className="metrics">
            {[
              [tr("入力", "Input"), d.total.tokens.categories.inputUncached, tr("キャッシュを除く入力。yokeで起動したセッションの実測", "Input excluding cache, measured for sessions started from yoke")],
              [tr("キャッシュ読取", "Cache read"), d.total.tokens.categories.cacheRead],
              [tr("キャッシュ書込", "Cache write"), d.total.tokens.categories.cacheWrite],
              [tr("出力", "Output"), d.total.tokens.categories.outputTotal],
              [tr("合計", "Total"), d.total.tokens.derived.total, tr("キャッシュを含む入力＋出力。一部のセッションで内訳が欠けると未取得になります", "Input including cache, plus output. Not available if the breakdown is missing for some sessions")],
            ].map(([label, v, hint]) => (
              <div key={label as string} className="metric" title={`${hint ?? ""}\n${v === null || v === undefined ? "" : fmtNum(v as number)}`.trim()}>
                <div className="metric-label">{label}</div>
                <div className="metric-value">{v === null || v === undefined ? <span className="unknown">{tr("未取得", "Not available")}</span> : fmtTokens(v as number)}</div>
              </div>
            ))}
            <div className="metric" title={tr("CLIが報告した推定。確定請求ではありません", "Estimate reported by the CLI. Not a final bill")}>
              <div className="metric-label">{tr("推定費用", "Estimated cost")}</div>
              <div className="metric-value">{d.total.costUsd === null ? <span className="unknown">{tr("未取得", "Not available")}</span> : fmtUsd(d.total.costUsd)}</div>
            </div>
          </div>
          <Card
            title={<Hint text={d.range.timezone}>{tr("日別", "Daily")}</Hint>}
            actions={
              d.coverage.measured < d.coverage.runs ? (
                <Pill tone="amber" title={tr("計測できたセッション／期間内のセッション", "Measured sessions / sessions in the period")}>
                  {tr(<>計測 {d.coverage.measured}/{d.coverage.runs}</>, <>Measured {d.coverage.measured}/{d.coverage.runs}</>)}
                </Pill>
              ) : undefined
            }
          >
            <DailyChart days={d.daily} />
          </Card>
          <div className="grid grid-tables">
            <GroupTable title="CLI" rows={d.byAdapter} label={(k) => ADAPTER[k] ?? k} />
            <GroupTable title={tr("モデル", "Model")} rows={d.byModel} label={(k) => k} />
            <GroupTable title={tr("プロジェクト", "Project")} rows={d.byProject} label={(k) => k} />
          </div>
          <Card title={<Hint text={tr("観測した日に計上します。途中から計測したセッションの、それ以前は補いません", "Counted on the day observed. For sessions measured partway through, earlier usage isn't filled in")}>{tr("セッション", "Sessions")}</Hint>}>
            <div className="tbl-scroll">
              <table className="tbl">
                <thead>
                  <tr>
                    <th>{tr("タスク", "Task")}</th>
                    <th>CLI</th>
                    <th>{tr("モデル", "Model")}</th>
                    <th className="num">{tr("入力", "Input")}</th>
                    <th className="num">{tr("キャッシュ読取", "Cache read")}</th>
                    <th className="num">{tr("出力", "Output")}</th>
                    <th className="num">{tr("合計", "Total")}</th>
                    {sessionCost && <th className="num">{tr("推定費用", "Estimated cost")}</th>}
                  </tr>
                </thead>
                <tbody>
                  {(d.runs ?? []).map((r: any) => {
                    const c = r.usage?.tokens?.categories ?? {};
                    return (
                      <tr key={r.runId} className="click" onClick={() => navigate({ screen: "session", id: r.runId })}>
                        <td className="fill" title={`${sessionName(r)}${r.projectName ? ` — ${r.projectName}` : ""}`}>
                          {sessionName(r)} <span className="dim small">{r.projectName}</span>
                        </td>
                        <td className="nowrap">{ADAPTER[r.adapter]}</td>
                        <td className="dim nowrap">{r.modelLabel ?? "—"}</td>
                        <td className="num">{fmtTokens(c.inputUncached)}</td>
                        <td className="num">{fmtTokens(c.cacheRead)}</td>
                        <td className="num">{fmtTokens(c.outputTotal)}</td>
                        <td className="num" title={r.usage?.reason ?? ""}>{r.usage?.status === "partial" && tokenTotal(r.usage?.tokens) === null ? <Pill tone="amber">{tr("一部", "Partial")}</Pill> : fmtTokens(tokenTotal(r.usage?.tokens))}</td>
                        {sessionCost && <td className="num">{fmtUsd(r.usage?.costUsd)}</td>}
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </Card>
          <div className="grid grid-2">
            <Card title={<Hint text={tr("アカウント全体の値。ほかの計測とは合算せず、プロジェクト・モデルの絞り込みも効きません", "For the whole account. Not added to other measurements, and not filtered by project or model")}>{tr("アカウント履歴", "Account history")}</Hint>}>
              <AccountHistory rows={d.accountHistory} />
            </Card>
            <Card
              title={<Hint text={tr("残り回数・残りトークンは推定しません", "Remaining requests and tokens aren't estimated")}>{tr("利用枠", "Usage limits")}</Hint>}
              actions={
                <Button size="sm" title={tr("Codexの利用枠を取得", "Refresh Codex usage limits")} onClick={() => call("codex_account_refresh").then(() => toast("success", tr("取得しました", "Refreshed"))).catch(toastError)}>
                  {tr("取得", "Refresh")}
                </Button>
              }
            >
              <QuotaList quotas={quotas.data ?? []} />
            </Card>
          </div>
        </>
      )}
    </div>
  );
}

function GroupTable({ title, rows, label }: { title: string; rows: any[]; label: (k: string) => string }) {
  const cost = (rows ?? []).some((r) => r.costUsd !== null && r.costUsd !== undefined);
  return (
    <Card title={title}>
      {(rows ?? []).length === 0 ? (
        <div className="dim">{tr("なし", "None")}</div>
      ) : (
        <div className="tbl-scroll">
          <table className="tbl">
            <thead>
              <tr>
                <th />
                <th className="num">{tr("入力", "Input")}</th>
                <th className="num">{tr("出力", "Output")}</th>
                <th className="num">{tr("合計", "Total")}</th>
                {cost && <th className="num">{tr("推定費用", "Estimated cost")}</th>}
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.key}>
                  <td className="fill" title={label(r.key)}>
                    {label(r.key)}
                  </td>
                  <td className="num">{fmtTokens(r.tokens.categories.inputUncached)}</td>
                  <td className="num">{fmtTokens(r.tokens.categories.outputTotal)}</td>
                  <td className="num">{r.tokens.derived.total === null ? <Pill tone="amber">{tr("一部", "Partial")}</Pill> : fmtTokens(r.tokens.derived.total)}</td>
                  {cost && <td className="num">{fmtUsd(r.costUsd)}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Card>
  );
}

function AccountHistory({ rows }: { rows: any[] }) {
  if (!rows || rows.length === 0)
    return (
      <div className="dim small" title={tr("Codexのapp-serverが提供する場合のみ取得します（Claude Codeには公式の取得経路がありません）", "Only available when the Codex app-server provides it (Claude Code has no official source)")}>
        {tr("なし", "None")}
      </div>
    );
  const days = rows.map((r) => ({ day: String(r.periodStart).slice(0, 10), observed: true, values: { total: r.value } }));
  return (
    <>
      <StackedBars days={days} series={[{ key: "total", label: tr("総トークン", "Total tokens"), className: "bar-total" }]} format={fmtTokens} height={140} />
    </>
  );
}
