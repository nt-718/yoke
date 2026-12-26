// S01 ダッシュボード：対応待ち・レビュー待ち・稼働数、対応待ちの一覧、レビュー待ち、状態別のセッション、重い会話（並びは DEC-20261210-dashboard-visual-hierarchy）。
import { useMemo, useRef, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery, useTick } from "../../shared/api/useQuery";
import { openNewWorkForSelected, useUi } from "../../app/navigation/store";
import { Branch, Card, Empty, ErrorBox, Hint, Icon, Loading, MetricCard, Pill, StackedBars, StatusDot, Button } from "../../shared/ui";
import { PageHead } from "../../app/window/PageHead";
import { ADAPTER, addDays, effectiveActivity, fmtDuration, fmtNum, fmtPct, fmtRelative, fmtTime, fmtTokens, sessionLabel, sessionName, sourceLabel, tokenTotal } from "../../shared/format";
import { openViewInWorkspace } from "../workspace/actions";
import { TaskArchiveActions } from "../tasks/TaskArchive";
import { StartFromFolder } from "../projects/ProjectRepos";
import { plural, tr } from "../../shared/i18n";
import { useNowAll } from "../sessions/activity/now";
import { NowLine } from "../sessions/activity/NowLine";
import { RecentContext } from "../context/RunContext";
import { groupSessions, type SessionGroup } from "./groups";
import { useToday } from "../../shared/today";
import { sessionsEmptyKind, useDashboardFilters, type RangeKey } from "./filters";

const ATTENTION_ID = "dashboard-attention";

/** ダッシュボードの注意事項（対応待ち）へスクロールする。画面の切替直後でも描画を待って移動する */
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
    ["runs", "usage", "attention", "tasks", "quota", "projects", "settings"],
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
  const showReview = () => {
    if ((review.data ?? []).length === 0) return;
    reviewRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
    setReviewFlash(true);
    setTimeout(() => setReviewFlash(false), 1200);
  };
  // 初回（プロジェクトなし）：絞り込みや空のカードは出さず、次にすること1つだけを出す（DEC-20261128-stress-free-usability）
  if (projects.data && !hasProjects) {
    return (
      <div className="content">
        <h1 className="sr-only">{tr("ダッシュボード", "Dashboard")}</h1>
        {agents.data && !cliReady && <CliNotice />}
        <Card>
          <Empty title={tr("プロジェクトなし", "No projects")} action={<StartFromFolder />} />
        </Card>
      </div>
    );
  }
  const groups = groupSessions(sessions);
  const groupLabel: Record<SessionGroup, string> = { attention: tr("対応待ち", "Needs attention"), live: tr("稼働中", "Running"), ended: tr("終了", "Ended") };
  const attention: any[] = d?.attention ?? [];
  // 上から「対応待ち → レビュー待ち → セッション」。急ぐものほど上・左に置き、急がない「重い会話」は横の列へ（DEC-20261210-dashboard-visual-hierarchy）
  return (
    <div className="content">
      {/* プロジェクト・CLI はページ全体に効く。期間はセッション表だけに効くので、セッションのカードに置く（DEC-20261213-dashboard-filters） */}
      <PageHead>
        <h1 className="sr-only">{tr("ダッシュボード", "Dashboard")}</h1>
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
      <ErrorBox error={q.error} onRetry={q.reload} />
      {agents.data && !cliReady && <CliNotice />}
      {q.loading && !d && <Loading />}
      {d && (
        <div className="dash">
          <div className="metrics">
            <div className={d.kpis.attention.value > 0 ? "metric-attn" : ""} style={{ display: "contents" }}>
              <MetricCard label={tr("対応待ち", "Needs attention")} metric={d.kpis.attention} format={(v) => fmtNum(v)} onClick={d.kpis.attention.value > 0 ? () => scrollToAttention() : undefined} actionLabel={tr("対応待ちへ", "Go to items needing attention")} />
            </div>
            <MetricCard label={tr("レビュー待ち", "Needs review")} metric={d.kpis.reviewTasks} format={(v) => fmtNum(v)} onClick={d.kpis.reviewTasks.value > 0 ? showReview : undefined} actionLabel={tr("一覧へ", "Go to list")} />
            <MetricCard label={tr("稼働中", "Running")} metric={d.kpis.liveRuns} format={(v) => fmtNum(v)} onClick={d.kpis.liveRuns.value > 0 ? () => navigate({ screen: "workspace" }) : undefined} actionLabel={tr("ワークスペースへ", "Go to workspace")} />
          </div>
          <div className="grid-main-side dash-cols">
            <div>
              {/* 対応待ち（受信箱はここへ統合した。DEC-20261127-less-screen-duplication）。ステータスラインの「対応待ち」からここへ移動する。なければ出さない（件数は上の行にある） */}
              {attention.length > 0 && (
                <div id={ATTENTION_ID}>
                  <Card title={<Hint text={tr("開いて、セッションの中で答えます。ここで消しても承認はされません", "Open the session and answer there. Dismissing it here doesn't approve it")}>{tr("対応待ち", "Needs attention")}</Hint>} actions={<span className="dim small">{attention.length}</span>}>
                    <div className="attn-list">
                      {attention.map((a: any) => (
                        <AttentionItem key={a.id} a={a} onOpen={() => navigate({ screen: "session", id: a.runId })} onDismiss={() => call<void>("attention_dismiss", { id: a.id }).catch((err) => toast("error", errorMessage(err)))} />
                      ))}
                    </div>
                  </Card>
                </div>
              )}
              {(review.data ?? []).length > 0 && (
                <div ref={reviewRef} className={reviewFlash ? "flash" : ""}>
                  <ReviewList tasks={review.data ?? []} />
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
                          <SessionRow key={s.sessionId ?? s.runId} s={s} step={now[s.runId]?.step ?? null} onOpen={() => navigate({ screen: "session", id: s.runId })} />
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

/** 対応待ちの1件。押してほしいのは「開いて答える」。消すは控えめに（DEC-20261210-dashboard-visual-hierarchy） */
function AttentionItem({ a, onOpen, onDismiss }: { a: any; onOpen: () => void; onDismiss: () => Promise<void> }) {
  const kindLabel = ({ approval: tr("承認待ち", "Needs approval"), input: tr("入力待ち", "Needs input"), error: tr("エラー", "Error"), review: tr("レビュー", "Review") } as Record<string, string>)[a.kind] ?? a.kind;
  const answer = a.kind === "approval" || a.kind === "input";
  return (
    <div className={`attn attn-${a.kind}`} onClick={onOpen} title={tr("クリックでセッションを開く", "Click to open the session")}>
      <div className="row">
        <Pill tone={a.kind === "error" ? "red" : "amber"}>{kindLabel}</Pill>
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
            {answer ? tr("開いて答える", "Open and answer") : tr("開く", "Open")}
          </Button>
        </span>
      </div>
    </div>
  );
}

/** セッション表の1行。同じセッションの再開は1行にまとめてある（DEC-20261130-resumed-runs-one-row）。開くのは最新のrun */
function SessionRow({ s, step, onOpen }: { s: any; step: any; onOpen: () => void }) {
  const a = effectiveActivity(s.processState, s.activityState);
  const total = tokenTotal(s.usage?.tokens);
  const tone = s.openApprovals > 0 ? "amber" : a.tone;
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
          <span style={{ color: tone === "amber" ? "var(--amber)" : undefined }}>{s.openApprovals > 0 ? tr("承認待ち", "Needs approval") : a.label}</span>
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

export function DailyChart({ days }: { days: any[] }) {
  const series = [
    { key: "input", label: tr("入力", "Input"), className: "bar-input" },
    { key: "cacheRead", label: tr("キャッシュ読取", "Cache read"), className: "bar-cache-read" },
    { key: "cacheWrite", label: tr("キャッシュ書込", "Cache write"), className: "bar-cache-write" },
    { key: "output", label: tr("出力", "Output"), className: "bar-output" },
  ];
  const rows = (days ?? []).map((d) => {
    const c = d.tokens?.categories ?? {};
    return {
      day: d.day,
      observed: d.observed,
      values: { input: c.inputUncached ?? (c.inputUncached === undefined && c.inputTotal != null ? c.inputTotal : null), cacheRead: c.cacheRead ?? null, cacheWrite: c.cacheWrite ?? null, output: c.outputTotal ?? null },
    };
  });
  if (rows.every((r) => !r.observed)) return <Empty title={tr("計測なし", "No measurements")} />;
  return <StackedBars days={rows} series={series} format={(v) => fmtTokens(v)} />;
}

export function QuotaList({ quotas }: { quotas: any[] }) {
  if (!quotas || quotas.length === 0)
    return (
      <div className="dim small" title={tr("Claude Code: status lineのrate_limits／Codex: app-server", "Claude Code: rate_limits from the status line / Codex: app-server")}>
        {tr("未取得", "Not available")}
      </div>
    );
  return (
    <div className="col">
      {quotas.map((q, i) =>
        q.accountStatus ? (
          <div key={i} className="notice small">
            {tr(<>Codexアカウント: {q.accountStatus.error ?? q.accountStatus.display ?? "取得できませんでした"}</>, <>Codex account: {q.accountStatus.error ?? q.accountStatus.display ?? "Couldn't be retrieved"}</>)}
          </div>
        ) : (
          <div key={i}>
            <div className="row small">
              <span className="grow ellipsis" title={q.displayName}>
                {tr(<>{q.displayName}・{q.windowId}</>, <>{q.displayName} · {q.windowId}</>)}
                {q.windowDurationMins ? tr(`（${q.windowDurationMins >= 1440 ? `${Math.round(q.windowDurationMins / 1440)}日` : `${Math.round(q.windowDurationMins / 60)}時間`}枠）`, ` (${q.windowDurationMins >= 1440 ? `${Math.round(q.windowDurationMins / 1440)}-day` : `${Math.round(q.windowDurationMins / 60)}-hour`} window)`) : ""}
              </span>
              <b>{fmtPct(q.usedPercentage)}</b>
              {q.status === "stale" && <Pill tone="muted">{tr("古い値", "Stale")}</Pill>}
            </div>
            <div className={`meter ${q.usedPercentage >= 95 ? "crit" : q.usedPercentage >= 80 ? "warn" : ""}`}>
              <i style={{ width: `${Math.min(100, q.usedPercentage ?? 0)}%` }} />
            </div>
            <div className="dim small">
              <span title={tr(`取得元: ${sourceLabel(q.source)}`, `Source: ${sourceLabel(q.source)}`)}>{tr(<>リセット {fmtTime(q.resetsAt)}・取得 {fmtRelative(q.observedAt)}</>, <>Resets {fmtTime(q.resetsAt)} · updated {fmtRelative(q.observedAt)}</>)}</span>
            </div>
          </div>
        ),
      )}
    </div>
  );
}
