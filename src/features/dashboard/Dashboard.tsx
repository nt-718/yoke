// S01 ホーム（内部の名前は dashboard）：決めていただくこと・任せていること・レビュー待ち・状態別のセッション・重い会話（DEC-20261226-hand-off。並びは DEC-20261210-dashboard-visual-hierarchy）。
import { useMemo, useRef, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery, useTick } from "../../shared/api/useQuery";
import { openNewWorkForSelected, useUi } from "../../app/navigation/store";
import { Branch, Card, Empty, ErrorBox, Hint, Icon, Loading, Pill, StatusDot, Button } from "../../shared/ui";
import { PageHead } from "../../app/window/PageHead";
import { ADAPTER, addDays, effectiveActivity, fmtDuration, fmtRelative, fmtTime, fmtTokens, sessionLabel, sessionName, tokenTotal } from "../../shared/format";
import { openViewInWorkspace } from "../workspace/actions";
import { TaskArchiveActions } from "../tasks/TaskArchive";
import { StartFromFolder } from "../projects/ProjectRepos";
import { plural, tr } from "../../shared/i18n";
import { useNowAll } from "../sessions/activity/now";
import { NowLine } from "../sessions/activity/NowLine";
import { WorkAsk, WorkLine } from "../executions/WorkList";
import { shortText, type ActiveWork } from "../executions/active";
import { useActiveWork } from "../executions/useActive";
import { rowGroup } from "../../app/navigation/navSessions";
import { RecentContext } from "../context/RunContext";
import { groupSessions, type SessionGroup } from "./groups";
import { useToday } from "../../shared/today";
import { sessionsEmptyKind, useDashboardFilters, type RangeKey } from "./filters";

const ATTENTION_ID = "dashboard-attention";

/** ホームの「決めていただくこと」へスクロールする。画面の切替直後でも描画を待って移動する */
export function scrollToAttention(tries = 20) {
  const el = document.getElementById(ATTENTION_ID);
  if (el) {
    el.scrollIntoView({ block: "start", behavior: "smooth" });
    return;
  }
  if (tries > 0) requestAnimationFrame(() => scrollToAttention(tries - 1));
}

export function Dashboard() {
  const navigate = useUi((s) => s.navigate);
  const toast = useUi((s) => s.toast);
  const reviewRef = useRef<HTMLDivElement>(null);
  const [reviewFlash, setReviewFlash] = useState(false);
  // 絞り込みは画面の中で覚え、ページを離れて戻っても選んだまま（DEC-20261213-dashboard-filters）
  const { range, projectId, adapter, sort, set: setFilters, clearScope } = useDashboardFilters();
  const now = useNowAll();
  // 経過の表示を進める。動いているセッションがあれば、いまの動きの秒と揃えて毎秒（DEC-20261202-live-activity-in-overview）
  useTick(Object.values(now).some((e) => e.step) ? 1000 : 30000);
  // 「今日」は設定のタイムゾーンの日付。Rust が 0:00 の境目を数える基準と同じ（DEC-20261212-today-by-timezone）
  const today = useToday();
  const from = range === "today" ? today : addDays(today, range === "7d" ? -6 : -29);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  const q = useQuery(
    ["runs", "usage", "attention", "tasks", "projects", "settings"],
    () => call<any>("dashboard_query", { request: { range: { from, to: today }, filters: { projectId: projectId || null, adapter: adapter || null } } }),
    [from, today, projectId, adapter],
  );
  const d = q.data;
  const sessions = useMemo(() => {
    const rows = [...(d?.sessions ?? [])];
    if (sort === "updated") rows.sort((a, b) => String(b.activityUpdatedAt ?? b.startedAt).localeCompare(String(a.activityUpdatedAt ?? a.startedAt)));
    if (sort === "tokens") rows.sort((a, b) => (tokenTotal(b.usage?.tokens) ?? -1) - (tokenTotal(a.usage?.tokens) ?? -1));
    return rows;
  }, [d?.sessions, sort]);

  const hasProjects = (projects.data ?? []).length > 0;
  const agents = useQuery(["agents"], () => call<any[]>("agent_list"), []);
  const cliReady = (agents.data ?? []).some((a) => a.selected && a.exists);
  // 確認待ち（アーカイブしていない、AIの作業が止まっているタスク。DEC-20261127-archive-instead-of-status）。件数から対象へ移動し、差分の確認とアーカイブまで進める
  const review = useQuery(["tasks", "runs"], () => call<any[]>("task_list", { filter: { awaiting: true, projectId: projectId || null, adapter: adapter || null } }), [projectId, adapter]);
  // 任せていること（DEC-20261226-hand-off）。進んでいる間は、まとめ役が応答を終えていてもレビュー待ちに入れない
  const workQ = useActiveWork();
  const work = (workQ.data ?? []).filter((w) => (!projectId || w.projectId === projectId) && (!adapter || w.adapter === adapter));
  const asks = work.filter((w) => w.waitingFor);
  const going = work.filter((w) => !w.waitingFor);
  const reviews = (review.data ?? []).filter((t) => !work.some((w) => w.taskId === t.id));
  const showReview = () => {
    reviewRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
    setReviewFlash(true);
    setTimeout(() => setReviewFlash(false), 1200);
  };
  // 初回（プロジェクトなし）：絞り込みや空のカードは出さず、次にすること1つだけを出す（DEC-20261128-stress-free-usability）
  if (projects.data && !hasProjects) {
    return (
      <div className="content">
        <h1 className="sr-only">{tr("ホーム", "Home")}</h1>
        {agents.data && !cliReady && <CliNotice />}
        <Card>
          <Empty title={tr("プロジェクトなし", "No projects")} action={<StartFromFolder />} />
        </Card>
      </div>
    );
  }
  const workOf = (s: any): ActiveWork | undefined => work.find((w) => w.parentSessionId === s.sessionId);
  const groups = groupSessions(sessions, (s: any) => rowGroup(s, workOf(s)));
  const groupLabel: Record<SessionGroup, string> = { attention: tr("対応待ち", "Needs attention"), live: tr("稼働中", "Running"), ended: tr("終了", "Ended") };
  const attention: DashboardAttention[] = d?.attention ?? [];
  const need = asks.length + attention.length;
  const live = Number(d?.kpis.liveRuns.value ?? 0);
  // 上から「決めていただくこと → 任せていること → レビュー待ち → セッション」。急ぐものほど上・左に置き、急がない「重い会話」は横の列へ（DEC-20261210-dashboard-visual-hierarchy）
  return (
    <div className="content">
      {/* プロジェクト・CLI はページ全体に効く。期間はセッション表だけに効くので、セッションのカードに置く（DEC-20261213-dashboard-filters） */}
      <PageHead>
        <select className="select-quiet" value={projectId} onChange={(e) => setFilters({ projectId: e.target.value })} aria-label={tr("プロジェクト", "Project")}>
          <option value="">{tr("すべてのプロジェクト", "All projects")}</option>
          {(projects.data ?? []).map((p) => (
            <option key={p.id} value={p.id}>
              {p.displayName}
            </option>
          ))}
        </select>
        <select className="select-quiet" value={adapter} onChange={(e) => setFilters({ adapter: e.target.value })} aria-label="CLI">
          <option value="">{tr("すべてのCLI", "All CLIs")}</option>
          <option value="claude_code">Claude Code</option>
          <option value="codex">Codex</option>
        </select>
      </PageHead>
      <ErrorBox error={q.error ?? workQ.error} onRetry={() => { q.reload(); workQ.reload(); }} />
      {agents.data && !cliReady && <CliNotice />}
      {q.loading && !d && <Loading />}
      {d && (
        <div className="dash">
          {/* 数字の並びではなく、いま手が要るかを1文で言う。ほかの件数は、押すとその一覧へ */}
          <header className="home-head">
            <h1>{need > 0 ? tr(`決めていただくことが${need}件あります`, `${plural(need, "thing needs", "things need")} your decision`) : tr("いま決めていただくことはありません", "Nothing needs your decision right now")}</h1>
            <div className="home-lead">
              {going.length > 0 && <span>{tr(`任せていること ${going.length}`, `Handed off ${going.length}`)}</span>}
              {reviews.length > 0 && (
                <button className="link-quiet" onClick={showReview}>
                  {tr(`レビュー待ち ${reviews.length}`, `Needs review ${reviews.length}`)}
                </button>
              )}
              {live > 0 && (
                <button className="link-quiet" onClick={() => navigate({ screen: "workspace" })}>
                  {tr(`稼働中 ${live}`, `Running ${live}`)}
                </button>
              )}
            </div>
          </header>
          <div className="grid-main-side dash-cols">
            <div>
              {/* 決めていただくこと：任せたことの問いと、CLI の確認・入力（受信箱はここへ統合した。DEC-20261127-less-screen-duplication）。ステータスラインの「対応待ち」からここへ移動する。なければ出さない */}
              {need > 0 && <div id={ATTENTION_ID} />}
              {asks.map((w) => (
                <WorkAsk key={w.id} w={w} />
              ))}
              {attention.length > 0 && (
                <div>
                  <Card title={<Hint text={tr("開いて、セッションの中で答えます。ここで消しても承認はされません", "Open the session and answer there. Dismissing it here doesn't approve it")}>{tr("会話で答えること", "Answer in the conversation")}</Hint>} actions={<span className="dim small">{attention.length}</span>}>
                    <div className="attn-list">
                      {attention.map((a) => (
                        <AttentionItem key={a.id} a={a} onOpen={() => navigate({ screen: "session", id: a.runId })} onDismiss={() => call<void>("attention_dismiss", { id: a.id }).catch((err) => toast("error", errorMessage(err)))} />
                      ))}
                    </div>
                  </Card>
                </div>
              )}
              {going.length > 0 && (
                <Card title={tr("任せていること", "Handed off")} actions={<span className="dim small">{going.length}</span>}>
                  {going.map((w) => (
                    <WorkLine key={w.id} w={w} />
                  ))}
                </Card>
              )}
              {reviews.length > 0 && (
                <div ref={reviewRef} className={reviewFlash ? "flash" : ""}>
                  <ReviewList tasks={reviews} />
                </div>
              )}
              <Card
                title={tr("セッション", "Sessions")}
                actions={
                  <span className="row">
                    <div className="seg seg-sm" role="radiogroup" aria-label={tr("期間", "Period")}>
                      {(
                        [
                          ["today", tr("今日", "Today")],
                          ["7d", tr("7日", "7 days")],
                          ["30d", tr("30日", "30 days")],
                        ] as [RangeKey, string][]
                      ).map(([k, label]) => (
                        <label key={k} className={`seg-item ${range === k ? "on" : ""}`}>
                          <input type="radio" name="dashboard-range" checked={range === k} onChange={() => setFilters({ range: k })} />
                          {label}
                        </label>
                      ))}
                    </div>
                    <select className="select-quiet" value={sort} onChange={(e) => setFilters({ sort: e.target.value as any })} aria-label={tr("並び替え", "Sort")}>
                      <option value="updated">{tr("更新順", "By last update")}</option>
                      <option value="tokens">{tr("トークン順", "By tokens")}</option>
                    </select>
                  </span>
                }
              >
                {sessions.length === 0 ? (
                  <SessionsEmpty range={range} projectId={projectId} adapter={adapter} onClearScope={clearScope} onWiden={() => setFilters({ range: "30d" })} />
                ) : (
                  <table className="tbl dash-tbl">
                    <thead>
                      <tr>
                        <th>{tr("タスク", "Task")}</th>
                        <th>{tr("状態", "Status")}</th>
                        <th>CLI</th>
                        <th>{tr("経過", "Elapsed")}</th>
                        <th className="num">{tr("トークン", "Tokens")}</th>
                        <th className="num">{tr("更新", "Updated")}</th>
                      </tr>
                    </thead>
                    {groups.map(({ group, rows }) => (
                      <tbody key={group} className={`tbl-group tbl-group-${group}`}>
                        {/* 状態ごとの見出し行（DEC-20261210-dashboard-visual-hierarchy） */}
                        <tr className="tbl-group-head">
                          <th colSpan={6}>
                            {groupLabel[group]} <span className="dim">{rows.length}</span>
                          </th>
                        </tr>
                        {rows.map((s) => (
                          <SessionRow key={s.sessionId ?? s.runId} s={s} work={workOf(s)} step={now[s.runId]?.step ?? null} onOpen={() => navigate({ screen: "session", id: s.runId })} />
                        ))}
                      </tbody>
                    ))}
                  </table>
                )}
              </Card>
            </div>
            {/* 重い会話（DEC-20261205-context-review）：急がないので横の列。なければ列ごと出さない */}
            <HeavyConversations projectId={projectId} adapter={adapter} />
          </div>
        </div>
      )}
    </div>
  );
}

interface DashboardAttention {
  id: string;
  runId: string;
  kind: "approval" | "input";
  sessionTitle: string | null;
  taskTitle: string;
  createdAt: string;
  summary: string | null;
  projectName: string;
  adapter: string;
  weak: boolean;
}

/** 会話で答えることの1件。押してほしいのは「開いて答える」。消すは控えめに（DEC-20261210-dashboard-visual-hierarchy） */
function AttentionItem({ a, onOpen, onDismiss }: { a: DashboardAttention; onOpen: () => void; onDismiss: () => Promise<void> }) {
  const kindLabel = a.kind === "approval" ? tr("承認待ち", "Needs approval") : tr("入力待ち", "Needs input");
  return (
    <div className="attn" onClick={onOpen} title={tr("クリックでセッションを開く", "Click to open the session")}>
      <div className="row">
        <Pill tone="amber">{kindLabel}</Pill>
        <b className="ellipsis grow">{sessionName(a)}</b>
        <span className="dim small nowrap">{fmtRelative(a.createdAt)}</span>
      </div>
      {a.summary && (
        <div className="attn-summary ellipsis" title={a.summary}>
          {a.summary}
        </div>
      )}
      <div className="row">
        <span className="dim small ellipsis grow">
          {tr(<>{a.projectName} ・ {ADAPTER[a.adapter]}</>, <>{a.projectName} · {ADAPTER[a.adapter]}</>)}
          {a.weak ? tr("（通知由来・推定）", " (from a notification, estimated)") : ""}
        </span>
        <span className="row attn-actions" onClick={(e) => e.stopPropagation()}>
          <Button size="sm" variant="ghost" icon="close" title={tr("消す（CLI側の承認状態は変わりません）", "Dismiss (doesn't change its approval state in the CLI)")} onClick={onDismiss} />
          <Button size="sm" variant="primary" onClick={onOpen}>
            {tr("開いて答える", "Open and answer")}
          </Button>
        </span>
      </div>
    </div>
  );
}

/** セッション表の1行。同じセッションの再開は1行にまとめてある（DEC-20261130-resumed-runs-one-row）。開くのは最新のrun */
function SessionRow({ s, work, step, onOpen }: { s: any; work?: ActiveWork; step: any; onOpen: () => void }) {
  const a = effectiveActivity(s.processState, s.activityState);
  const total = tokenTotal(s.usage?.tokens);
  const tone = s.openApprovals > 0 || work?.waitingFor ? "amber" : work && work.state !== "paused" ? "teal" : a.tone;
  return (
    <tr className="click" onClick={onOpen}>
      <td className="fill">
        <div className="ellipsis dash-task" title={s.sessionTitle ? s.taskTitle : undefined}>
          {sessionLabel(s)}
        </div>
        <div className="dim small ellipsis">{s.projectName}</div>
      </td>
      <td className="now-cell">
        <span className="row nowrap" title={tr(`${s.activityReason ?? ""}\n取得元: ${s.activitySource ?? "—"}\n更新: ${fmtTime(s.activityUpdatedAt)}`, `${s.activityReason ?? ""}\nSource: ${s.activitySource ?? "—"}\nUpdated: ${fmtTime(s.activityUpdatedAt)}`)}>
          <StatusDot tone={tone} live={!!step && s.openApprovals === 0} />
          <span style={{ color: tone === "amber" ? "var(--amber)" : undefined }}>{s.openApprovals > 0 ? tr("承認待ち", "Needs approval") : work ? shortText(work) : a.label}</span>
        </span>
        {/* いまの動き（DEC-20261202-live-activity-in-overview） */}
        {step && (
          <div className="small">
            <NowLine step={step} />
          </div>
        )}
      </td>
      <td className="nowrap">
        {ADAPTER[s.adapter]}
        <div className="dim small">{s.modelLabel ?? "—"}</div>
      </td>
      <td className="dim nowrap">
        {fmtDuration(s.startedAt, s.endedAt)}
        {(s.runCount ?? 1) > 1 && (
          <div className="small" title={tr("期間内に起動した回数（再開を含む）。経過は最新の起動、トークンは合計", "Number of launches in the period, including resumes. Elapsed is for the latest launch; tokens are the total")}>
            {tr(<>起動 {s.runCount}回</>, <>{plural(s.runCount, "launch", "launches")}</>)}
          </div>
        )}
      </td>
      <td className="num" title={s.usage?.reason ?? ""}>
        {total !== null ? fmtTokens(total) : s.usage?.status === "partial" ? <Pill tone="amber">{tr("一部", "Partial")}</Pill> : <span className="dim">—</span>}
      </td>
      <td className="num dim">{fmtRelative(s.activityUpdatedAt ?? s.startedAt)}</td>
    </tr>
  );
}

/** 重い会話（DEC-20261205-context-review）。なければ何も出さない（横の列ごと消える） */
function HeavyConversations({ projectId, adapter }: { projectId: string; adapter: string }) {
  const navigate = useUi((s) => s.navigate);
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  // プロジェクト・CLI はページの絞り込みに合わせる。期間は使わず、いつも最近30日（見出しの横に書く。DEC-20261213-dashboard-filters）
  const q = useQuery(["runs"], () => call<any>("context_recent", { request: { limit: 8, projectId: projectId || null, adapter: adapter || null } }), [projectId, adapter]);
  const runs: any[] = q.data?.runs ?? [];
  if (runs.length === 0) return null;
  return (
    <aside className="dash-side">
      <Card actions={<span className="dim small" title={tr("期間の選択には合わせません", "Doesn't follow the period selection")}>{tr("最近30日", "Last 30 days")}</span>} title={<Hint text={tr("最近30日で、会話の量（文脈に入っていたトークン）の最大が多いセッション。区切るとここが小さくなります", "Sessions in the last 30 days with the largest peak conversation size (tokens in the context). Breaking long ones up shrinks these")}>{tr("重い会話", "Heavy conversations")}</Hint>}>
        <RecentContext runs={runs} warnTokens={Number(settings.data?.contextWarnTokens ?? 200000)} onOpen={(id) => navigate({ screen: "session", id })} />
      </Card>
    </aside>
  );
}

/** セッション表が0件のとき。なぜ0件かに合わせて、次の操作を1つ出す（DEC-20261213-dashboard-filters） */
function SessionsEmpty({ range, projectId, adapter, onClearScope, onWiden }: { range: RangeKey; projectId: string; adapter: string; onClearScope: () => void; onWiden: () => void }) {
  const kind = sessionsEmptyKind({ range, projectId, adapter });
  if (kind === "scoped")
    return (
      <Empty title={tr("この絞り込みに合うセッションなし", "No sessions match these filters")} action={<Button size="sm" onClick={onClearScope}>{tr("絞り込みを戻す", "Clear filters")}</Button>}>
        {tr("プロジェクト・CLI を「すべて」に戻すと出ます", "Set the project and CLI back to “All” to see them")}
      </Empty>
    );
  if (kind === "short-range")
    return <Empty title={range === "today" ? tr("今日のセッションなし", "No sessions today") : tr("この7日のセッションなし", "No sessions in the last 7 days")} action={<Button size="sm" onClick={onWiden}>{tr("30日に広げる", "Show 30 days")}</Button>} />;
  return <Empty title={tr("セッションなし", "No sessions")} action={<Button size="sm" variant="primary" icon="plus" onClick={openNewWorkForSelected}>{tr("新しい作業", "New work")}</Button>} />;
}

/** CLIが未検出のときの案内（作業開始の前に設定できるように）。 */
function CliNotice() {
  const toast = useUi((s) => s.toast);
  const navigate = useUi((s) => s.navigate);
  return (
    <div className="notice notice-amber row row-wrap">
      <Icon name="alert" />
      <span className="grow">{tr("Claude Code・Codexが見つかりません", "Claude Code and Codex not found")}</span>
      <Button size="sm" variant="primary" icon="refresh" busyLabel={tr("検出中…", "Detecting…")} onClick={() => call<any[]>("agent_detect").then((l) => toast(l.some((a) => a.selected && a.exists) ? "success" : "info", l.some((a) => a.selected && a.exists) ? tr("CLIを検出しました", "CLI detected") : tr("CLIが見つかりませんでした", "No CLI found"))).catch((e) => toast("error", errorMessage(e)))}>
        {tr("検出", "Detect")}
      </Button>
      <Button size="sm" icon="settings" onClick={() => navigate({ screen: "settings", id: "cli" })}>
        {tr("設定", "Settings")}
      </Button>
    </div>
  );
}

/** 確認待ちのタスク（AIの作業が止まっている）：差分の確認・タスク詳細・アーカイブへ1クリックで進む。 */
function ReviewList({ tasks }: { tasks: any[] }) {
  const navigate = useUi((s) => s.navigate);
  return (
    <Card title={<Hint text={tr("セッションが終了したか、応答を終えたタスク。アーカイブすると外れます", "Tasks whose session exited or finished responding. Archive to remove them from this list")}>{tr("レビュー待ち", "Needs review")}</Hint>} actions={<span className="dim small">{tasks.length}</span>}>
      <div className="review-list">
        {tasks.map((t) => (
          <div key={t.id} className="review-item">
            <div className="row">
              <a href="#" className="grow ellipsis link-quiet" onClick={(e) => { e.preventDefault(); navigate({ screen: "task", id: t.id }); }}>
                <b>{t.title}</b>
              </a>
              <span className="dim small">{t.projectName}</span>
              {t.latestRunBranch && (
                <span className="dim small mono">
                  <Branch>{t.latestRunBranch}</Branch>
                </span>
              )}
              <span className="dim small">{fmtRelative(t.updatedAt)}</span>
            </div>
            <div className="row">
              {t.latestRunId ? (
                <Button size="sm" icon="branch" onClick={() => openViewInWorkspace({ type: "changes", target: `run:${t.latestRunId}`, label: t.title, projectId: t.projectId, projectName: t.projectName }, "auto")}>
                  {tr("変更を見る", "View changes")}
                </Button>
              ) : (
                <span className="dim small">—</span>
              )}
              {t.liveRuns > 0 && <Pill tone="teal">{tr(<>稼働中 {t.liveRuns}</>, <>Running {t.liveRuns}</>)}</Pill>}
              <div className="spacer" />
              <TaskArchiveActions taskId={t.id} task={t} showTitle={false} />
            </div>
          </div>
        ))}
      </div>
    </Card>
  );
}
