// スマホの一覧（DEC-230）：対応待ち・動いているもの・最近終わったもの。
import { tr } from "../shared/i18n";
import { call } from "../shared/ipc";
import { ADAPTER, effectiveActivity, fmtRelative } from "../shared/format";
import { Empty, ErrorBox, Loading, Pill } from "../shared/ui";
import { useQuery, useTick } from "../shared/useQuery";
import { asksLabel, isLive, needsAnswer, routeHash, runName, splitRuns, type PhoneAttention, type PhoneRun } from "./model";

export function RunList() {
  const runs = useQuery(["runs", "attention", "sessions", "tasks"], () => call<PhoneRun[]>("session_list"), []);
  const attention = useQuery(["attention", "runs"], () => call<PhoneAttention[]>("attention_list"), []);
  useTick(30_000);
  const s = splitRuns(runs.data ?? []);
  const ask = (r: PhoneRun) => (attention.data ?? []).find((a) => a.runId === r.runId);
  const section = (title: string, list: PhoneRun[]) =>
    list.length > 0 && (
      <section className="mb-sec">
        <h2>
          {title} <span className="dim">{list.length}</span>
        </h2>
        {list.map((r) => (
          <RunRow key={r.runId} r={r} ask={needsAnswer(r) ? ask(r) : undefined} />
        ))}
      </section>
    );
  return (
    <>
      <header className="mb-head">
        <h1 className="grow">yoke</h1>
        <a className="btn btn-secondary btn-md" href={routeHash({ screen: "new" })}>
          {tr("新しい作業", "New work")}
        </a>
      </header>
      <main className="mb-body">
        <ErrorBox error={runs.error} onRetry={runs.reload} />
        {runs.loading && !runs.data && <Loading />}
        {runs.data?.length === 0 && <Empty title={tr("セッションはまだありません", "No sessions yet")} />}
        {section(tr("対応待ち", "Needs you"), s.waiting)}
        {section(tr("稼働中", "Running"), s.live)}
        {section(tr("最近", "Recent"), s.ended)}
      </main>
    </>
  );
}

function RunRow({ r, ask }: { r: PhoneRun; ask?: PhoneAttention }) {
  const act = effectiveActivity(r.processState, r.activityState);
  return (
    <a className="mb-row" href={routeHash({ screen: "run", runId: r.runId })}>
      <span className="mb-row-top">
        <Pill tone={act.tone}>{asksLabel(ask) ?? act.label}</Pill>
        <span className="spacer" />
        <span className="dim small">{fmtRelative(isLive(r) ? (r.activityUpdatedAt ?? r.startedAt) : (r.endedAt ?? r.startedAt))}</span>
      </span>
      <b className="mb-row-name">{runName(r)}</b>
      {ask?.summary && <span className="mb-row-ask">{ask.summary}</span>}
      <span className="dim small ellipsis">{[r.projectName, r.branch, r.agentName ?? ADAPTER[r.adapter]].filter(Boolean).join(" · ")}</span>
    </a>
  );
}
