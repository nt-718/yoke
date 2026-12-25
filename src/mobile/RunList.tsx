// スマホの一覧（DEC-230・232・233）：対応待ち・次の指示待ち・作業中・最近終わったもの。
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { tr } from "../shared/i18n";
import { call } from "../shared/ipc";
import { ADAPTER, effectiveActivity, fmtRelative } from "../shared/format";
import { Button, Empty, ErrorBox, Loading, Pill } from "../shared/ui";
import { useQuery, useTick } from "../shared/useQuery";
import { asksLabel, routeHash, runName, showsState, splitRuns, type PhoneAttention, type PhoneRun, type PhoneSections } from "./model";
import { NowBrief, usePhoneNow } from "./now";
import { usePush } from "./push";
import { PushMenu, pushLabel } from "./PushMenu";

/** 「最近」に最初から出す件数 */
const RECENT = 5;

/** 会話から戻ったときに、同じ所を見せる（画面を閉じるまで） */
const kept = { top: 0, all: false };

export function RunList() {
  const runs = useQuery(["runs", "attention", "sessions", "tasks"], () => call<PhoneRun[]>("session_list"), []);
  const attention = useQuery(["attention", "runs"], () => call<PhoneAttention[]>("attention_list"), []);
  useTick(30_000);
  const [all, setAll] = useState(kept.all);
  // 聞かれていることまで届いてから並べる（後から行の高さが変わると、戻ったときの位置がずれる）
  const loaded = !!runs.data && (!!attention.data || !!attention.error);
  const s = splitRuns(loaded ? (runs.data ?? []) : []);
  const now = usePhoneNow(s.live.length > 0);

  const [push, setPush] = usePush();
  const [menu, setMenu] = useState(false);

  const body = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (loaded && body.current) body.current.scrollTop = kept.top;
  }, [loaded]);

  const section = (key: keyof PhoneSections, title: string, list: PhoneRun[], row: (r: PhoneRun) => ReactNode) =>
    list.length > 0 && (
      <section className="mb-sec">
        <h2>
          {title} <span className="dim">{s[key].length}</span>
        </h2>
        {list.map(row)}
      </section>
    );
  const plain = (key: keyof PhoneSections, ended = false) => (r: PhoneRun) => <RunRow key={r.runId} section={key} r={r} time={ended ? (r.endedAt ?? r.startedAt) : r.activityUpdatedAt} now={<NowBrief now={now[r.runId]} />} />;
  const recent = all ? s.ended : s.ended.slice(0, RECENT);
  return (
    <>
      <header className="mb-head">
        <h1 className="grow">yoke</h1>
        {push && (
          <button type="button" className="mb-more mb-push" aria-expanded={menu} onClick={() => setMenu(!menu)}>
            {pushLabel(push)}
          </button>
        )}
      </header>
      {menu && push && <PushMenu state={push} onChange={setPush} />}
      <main
        className="mb-body"
        ref={body}
        onScroll={(e) => {
          if (loaded) kept.top = e.currentTarget.scrollTop;
        }}
      >
        <ErrorBox error={runs.error} onRetry={runs.reload} />
        {!loaded && !runs.error && <Loading />}
        {runs.data?.length === 0 && <Empty title={tr("セッションはまだありません", "No sessions yet")} />}
        {section("waiting", tr("対応待ち", "Needs you"), s.waiting, (r) => (
          <WaitingRow key={r.runId} r={r} ask={(attention.data ?? []).find((a) => a.runId === r.runId)} />
        ))}
        {section("idle", tr("次の指示待ち", "Ready for the next instruction"), s.idle, plain("idle"))}
        {section("live", tr("作業中", "Working"), s.live, plain("live"))}
        {section("ended", tr("最近", "Recent"), recent, plain("ended", true))}
        {recent.length < s.ended.length && (
          <Button
            variant="ghost"
            onClick={() => {
              kept.all = true;
              setAll(true);
            }}
          >
            {tr(`もっと見る（${s.ended.length - recent.length}）`, `Show ${s.ended.length - recent.length} more`)}
          </Button>
        )}
      </main>
      <footer className="mb-bar">
        <a className="btn btn-primary btn-md" href={routeHash({ screen: "new" })}>
          {tr("＋ 新しい作業", "+ New work")}
        </a>
      </footer>
    </>
  );
}

const placeOf = (r: PhoneRun) => [r.projectName, r.agentName ?? ADAPTER[r.adapter]].filter(Boolean).join(" · ");

function WaitingRow({ r, ask }: { r: PhoneRun; ask?: PhoneAttention }) {
  const act = effectiveActivity(r.processState, r.activityState);
  return (
    <a className="mb-row mb-row-wait" href={routeHash({ screen: "run", runId: r.runId })}>
      <span className="mb-row-top">
        <Pill tone={act.tone}>{asksLabel(ask) ?? act.label}</Pill>
        <span className="grow" />
        <span className="small">{fmtRelative(r.activityUpdatedAt ?? r.startedAt)}</span>
      </span>
      <b className="mb-row-name">{runName(r)}</b>
      {ask?.summary && <span className="mb-row-ask">{ask.summary}</span>}
      <span className="small ellipsis">{placeOf(r)}</span>
    </a>
  );
}

function RunRow({ r, section, time, now }: { r: PhoneRun; section: keyof PhoneSections; time: string | null; now: ReactNode }) {
  const act = effectiveActivity(r.processState, r.activityState);
  return (
    <a className="mb-row" href={routeHash({ screen: "run", runId: r.runId })}>
      <b className="mb-row-name">{runName(r)}</b>
      {section === "live" && now}
      <span className="mb-row-top">
        {showsState(section, r) && <Pill tone={act.tone}>{act.label}</Pill>}
        <span className="dim small ellipsis">{placeOf(r)}</span>
        {time && <span className="dim small mb-row-time">· {fmtRelative(time)}</span>}
      </span>
    </a>
  );
}
