// 自動化（DEC-20261127-automations）：きっかけ（スケジュール・イベント）→やること。左に一覧、右に編集と実行の記録。
// 判定・実行はRust側。起動は手動と同じ通常の端末セッションで、承認が要る操作はCLIで止まる。
import { useEffect, useMemo, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { useViewState } from "../../shared/drafts";
import { askConfirm } from "../../shared/confirm";
import { Button, Card, Empty, ErrorBox, Field, Hint, Loading, Pill, Toggle } from "../../shared/ui";
import { PageHead } from "../../app/window/PageHead";
import { fmtRelative, fmtTime } from "../../shared/format";
import {
  ACTION_LABEL,
  EVENT_LABEL,
  OUTCOME,
  weekdayLabels,
  actionSummary,
  actionsFor,
  emptyForm,
  formFromAutomation,
  needsTask,
  requestFromForm,
  reviewPromptDefault,
  triggerSummary,
  type ActionKind,
  type AutomationForm,
  type EventKind,
  type TriggerKind,
} from "./model";
import { tr } from "../../shared/i18n";
import { LaunchSelects, useLaunchContext } from "../projects/LaunchFields";
import { EMPTY_LAUNCH } from "../tasks/taskLaunch";

export function Automations() {
  const list = useQuery(["automations"], () => call<any[]>("automation_list"), []);
  const [sel, setSel] = useViewState<string | "new" | null>("automations.sel", null);
  const pendingTask = useUi((s) => s.newAutomationTaskId);
  const takeNewAutomation = useUi((s) => s.takeNewAutomation);
  const [newFor, setNewFor] = useState<string | null>(null);
  useEffect(() => {
    if (pendingTask) {
      setNewFor(takeNewAutomation());
      setSel("new");
    }
  }, [pendingTask]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="content">
      <PageHead>
        <h1 className="sr-only">{tr("自動化", "Automations")}</h1>
        <Button
          variant="primary"
          icon="plus"
          onClick={() => {
            setNewFor(null);
            setSel("new");
          }}
        >
          {tr("作成", "Create")}
        </Button>
      </PageHead>
      <div className="grid" style={{ gridTemplateColumns: "300px minmax(0,1fr)" }}>
        <div>
          <ErrorBox error={list.error} onRetry={list.reload} />
          {list.data && list.data.length === 0 && (
            <Empty title={tr("なし", "None")} />
          )}
          <div className="listing">
            {(list.data ?? []).map((a) => (
              <div key={a.id} className={`list-item ${sel === a.id ? "on" : ""}`} onClick={() => setSel(a.id)}>
                <div className="row">
                  <b className="grow ellipsis">{a.name}</b>
                  {!a.enabled && <Pill tone="muted">{tr("無効", "Disabled")}</Pill>}
                  {a.enabled && a.poll && a.poll.ok === false && <Pill tone="red">{tr("確認エラー", "Check failed")}</Pill>}
                  {a.last && <Pill tone={OUTCOME[a.last.outcome]?.tone ?? "muted"}>{OUTCOME[a.last.outcome]?.label ?? a.last.outcome}</Pill>}
                </div>
                <div className="small ellipsis" title={triggerSummary(a.trigger, a.names)}>
                  {triggerSummary(a.trigger, a.names)}
                </div>
                <div className="small dim ellipsis">→ {actionSummary(a.action, a.names)}</div>
                {a.enabled && a.nextFireAt && <div className="small dim">{tr(<>次回 {fmtTime(a.nextFireAt)}</>, <>Next {fmtTime(a.nextFireAt)}</>)}</div>}
              </div>
            ))}
          </div>
        </div>
        <div>
          {sel ? (
            <AutomationEditor key={`${sel}:${newFor ?? ""}`} id={sel === "new" ? null : sel} taskId={newFor} onSaved={(id) => setSel(id)} onDeleted={() => setSel(null)} />
          ) : (
            <RecentFirings />
          )}
        </div>
      </div>
    </div>
  );
}

function TaskSelect({ value, onChange, tasks, emptyLabel, projectId }: { value: string; onChange: (v: string) => void; tasks: any[]; emptyLabel?: string; projectId?: string }) {
  const shown = tasks.filter((t) => !projectId || t.projectId === projectId);
  return (
    <select value={value} onChange={(e) => onChange(e.target.value)}>
      {emptyLabel !== undefined && <option value="">{emptyLabel}</option>}
      {emptyLabel === undefined && value === "" && <option value="">{tr("選択", "Select")}</option>}
      {shown.map((t) => (
        <option key={t.id} value={t.id}>
          {tr(<>{t.title}（{t.projectName}）</>, <>{t.title} ({t.projectName})</>)}
        </option>
      ))}
    </select>
  );
}

function AutomationEditor({ id, taskId, onSaved, onDeleted }: { id: string | null; taskId: string | null; onSaved: (id: string) => void; onDeleted: () => void }) {
  const { toast, navigate } = useUi();
  const q = useQuery(["automations"], () => (id ? call<any>("automation_get", { id }) : Promise.resolve(null)), [id]);
  const tasks = useQuery(["tasks"], () => call<any[]>("task_list", { filter: { archived: "all" } }), []);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  const [form, setForm] = useState<AutomationForm | null>(id ? null : emptyForm(taskId));
  const [rev, setRev] = useState<number | null>(null);
  const [err, setErr] = useState<unknown>(null);
  // タスクを作るプロジェクトの既定のエージェント（起動の設定の「既定」に出す）
  const targetProject = (projects.data ?? []).find((p) => p.id === form?.aProjectId) ?? null;
  const lctx = useLaunchContext(form?.launch ?? EMPTY_LAUNCH, targetProject);
  useEffect(() => {
    if (id && q.data && form === null) {
      setForm(formFromAutomation(q.data));
      setRev(q.data.revision);
    }
  }, [id, q.data]); // eslint-disable-line react-hooks/exhaustive-deps
  // アーカイブしたタスクは選んであるものだけ出す
  const taskList: any[] = (tasks.data ?? []).filter((t) => !t.archivedAt || t.id === form?.aTaskId || t.id === form?.fTaskId);
  const dirty = useMemo(() => {
    if (!form) return false;
    if (!id) return true;
    return q.data ? JSON.stringify(requestFromForm(form, lctx.codex)) !== JSON.stringify(requestFromForm(formFromAutomation(q.data), lctx.codex)) : false;
  }, [form, q.data, id, lctx.codex]);

  if (id && q.loading && !q.data) return <Loading />;
  if (id && q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!form) return <Loading />;
  const set = (patch: Partial<AutomationForm>) => setForm({ ...form, ...patch });
  const watching = form.triggerKind === "schedule" && !!form.watch;
  const kinds = actionsFor(form.triggerKind, form.event, watching ? form.watch : "");
  const taskRequired = needsTask(form);

  const save = async () => {
    setErr(null);
    try {
      const request = requestFromForm(form, lctx.codex);
      const r = id ? await call<any>("automation_update", { id, expectedRevision: rev, request }) : await call<any>("automation_create", { request });
      setForm(formFromAutomation(r));
      setRev(r.revision);
      toast("success", id ? tr("保存しました", "Saved") : tr("作成しました", "Created"));
      if (!id) onSaved(r.id);
    } catch (e) {
      setErr(e);
    }
  };
  const runNow = async () => {
    try {
      const r = await call<any>("automation_run_now", { id });
      toast(r?.outcome === "done" ? "success" : r?.outcome === "failed" ? "error" : "info", `${OUTCOME[r?.outcome]?.label ?? tr("実行", "Ran")}: ${r?.message ?? ""}`);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const remove = async () => {
    if (!(await askConfirm({ title: tr(`「${q.data?.name ?? ""}」を削除しますか？`, `Delete “${q.data?.name ?? ""}”?`), message: tr("元に戻せません。実行の記録は残ります。", "This can't be undone. Run records are kept."), label: tr("削除", "Delete") }))) return;
    try {
      await call("automation_delete", { id });
      toast("success", tr("削除しました", "Deleted"));
      onDeleted();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  return (
    <div className="stack">
      <Card
        title={id ? <Hint text={tr("yokeの起動中だけ動きます（ウィンドウを閉じても動きます）", "Runs only while yoke is running (even with the window closed)")}>{q.data?.name ?? ""}</Hint> : tr("新しい自動化", "New automation")}
        actions={
          id && q.data ? (
            <span className="row small">
              {q.data.enabled && q.data.nextFireAt && <span className="dim">{tr(<>次回 {fmtTime(q.data.nextFireAt)}</>, <>Next {fmtTime(q.data.nextFireAt)}</>)}</span>}
              <Toggle
                checked={!!q.data.enabled}
                label={tr("有効", "Enabled")}
                onChange={async (v) => {
                  try {
                    const r = await call<any>("automation_set_enabled", { id, enabled: v });
                    setRev(r.revision);
                    set({ enabled: r.enabled });
                  } catch (e) {
                    toast("error", errorMessage(e));
                  }
                }}
              />
            </span>
          ) : undefined
        }
      >
        <div className="auto-form">
          <Field label={tr("名前", "Name")}>
            <input value={form.name} onChange={(e) => set({ name: e.target.value })} placeholder={tr("依存関係の確認", "Check dependencies")} />
          </Field>

          <fieldset className="auto-block">
            <legend>{tr("きっかけ", "Trigger")}</legend>
            <div className="seg" role="radiogroup" aria-label={tr("きっかけの種類", "Trigger type")}>
              {(["schedule", "event"] as const).map((k: TriggerKind) => (
                <label key={k} className={`seg-item ${form.triggerKind === k ? "on" : ""}`}>
                  <input type="radio" name="trigger-kind" checked={form.triggerKind === k} onChange={() => set({ triggerKind: k })} />
                  {k === "schedule" ? tr("スケジュール", "Schedule") : tr("イベント", "Event")}
                </label>
              ))}
            </div>
            {form.triggerKind === "schedule" ? (
              <>
                <Field label={tr("繰り返し", "Repeat")}>
                  <select value={form.scheduleType} onChange={(e) => set({ scheduleType: e.target.value as any })} disabled={!!form.watch} title={form.watch ? tr("見に行くときは間隔で繰り返します", "Checking repeats at an interval") : undefined}>
                    <option value="daily">{tr("曜日", "Days of the week")}</option>
                    <option value="interval">{tr("間隔", "Interval")}</option>
                    <option value="once">{tr("1回", "Once")}</option>
                  </select>
                </Field>
                {form.scheduleType === "daily" && (
                  <div className="row row-wrap">
                    <input type="time" value={form.time} onChange={(e) => set({ time: e.target.value })} aria-label={tr("時刻", "Time")} />
                    {weekdayLabels().map((w, i) => (
                      <label key={w} className="pick-repo small">
                        <input
                          type="checkbox"
                          checked={form.weekdays.includes(i + 1)}
                          onChange={(e) => set({ weekdays: e.target.checked ? [...form.weekdays, i + 1] : form.weekdays.filter((d) => d !== i + 1) })}
                        />
                        {w}
                      </label>
                    ))}
                    {form.weekdays.length === 0 && <span className="dim small">{tr("毎日", "Every day")}</span>}
                  </div>
                )}
                {form.scheduleType === "interval" && (
                  <div className="row">
                    <input type="number" min={5} max={10080} value={form.minutes} onChange={(e) => set({ minutes: Number(e.target.value) })} aria-label={tr("間隔（分）", "Interval (minutes)")} style={{ width: 100 }} />
                    <span className="small">{tr("分", "minutes")}</span>
                  </div>
                )}
                {form.scheduleType === "once" && <input type="datetime-local" value={form.at} onChange={(e) => set({ at: e.target.value })} aria-label={tr("日時", "Date and time")} />}
                {/* 見に行くもの（DEC-20261208-scheduled-tasks-and-pr-checks）：yoke が確認し、見つけた1件ごとに動く。なければ起動しない */}
                <Field
                  label={tr("見に行くもの", "Check for")}
                  hint={
                    form.watch
                      ? tr("自分にレビュー依頼が来ている、開いたPR（下書きは除く）を yoke が gh で確認し、新しく見つかったPRごとに1回動きます。なければ何もしません。レビューを出して一覧から消えた後に、また依頼されたらもう1回動きます", "yoke checks open PRs requesting your review (drafts excluded) with gh, and runs once per newly found PR. Does nothing if there are none. Runs again if your review is requested again after it left the list")
                      : tr("なし：決まった時刻に毎回1回動きます", "None: runs once at each scheduled time")
                  }
                >
                  <select
                    value={form.watch}
                    onChange={(e) => {
                      const watch = e.target.value as "" | "github_review";
                      // 見に行くときは間隔で繰り返し、見つけたPRごとにタスクを作るのが基本。頼むことが空ならレビューの依頼を入れておく
                      set(
                        watch
                          ? {
                              watch,
                              scheduleType: "interval",
                              minutes: form.scheduleType === "interval" ? form.minutes : 15,
                              actionKind: "create_task",
                              prompt: form.prompt.trim() ? form.prompt : reviewPromptDefault(),
                            }
                          : { watch },
                      );
                    }}
                  >
                    <option value="">{tr("なし", "None")}</option>
                    <option value="github_review">{tr("GitHub の自分へのレビュー依頼", "GitHub review requests for me")}</option>
                  </select>
                </Field>
                {form.watch ? (
                  <>
                    <Field label={tr("リポジトリ", "Repositories")}>
                      <select value={form.ghScope} onChange={(e) => set({ ghScope: e.target.value as "project" | "all" })}>
                        <option value="project">{tr("作成先のプロジェクトのリポジトリ", "The target project's repositories")}</option>
                        <option value="all">{tr("すべて", "All")}</option>
                      </select>
                    </Field>
                    {id && q.data?.poll && <PollStatus poll={q.data.poll} />}
                    <div className="dim small">{tr("GitHubの読み取りには、ターミナルで導入・認証した gh を使います", "Reads GitHub with the gh you installed and signed in to in a terminal")}</div>
                  </>
                ) : (
                  <label className="toggle small" title={tr("スリープやyokeの終了で予定時刻を過ぎたとき、起動時に1回だけ実行します", "If the time passes while asleep or yoke isn't running, runs once at the next start")}>
                    <input type="checkbox" checked={form.catchUp} onChange={(e) => set({ catchUp: e.target.checked })} /> {tr("逃した予定を起動時に実行", "Run missed schedules at startup")}
                  </label>
                )}
              </>
            ) : (
              <>
                <Field label={tr("イベント", "Event")}>
                  <select value={form.event} onChange={(e) => set({ event: e.target.value as EventKind })}>
                    {(Object.keys(EVENT_LABEL) as EventKind[]).map((k) => (
                      <option key={k} value={k}>
                        {EVENT_LABEL[k]}
                      </option>
                    ))}
                  </select>
                </Field>
                {form.event === "approval_waiting" && (
                  <div className="row">
                    <input type="number" min={0} max={1440} value={form.fWaiting} onChange={(e) => set({ fWaiting: Number(e.target.value) })} aria-label={tr("承認待ちの分数", "Minutes waiting for approval")} style={{ width: 90 }} />
                    <span className="small">{tr("分以上", "minutes or more")}</span>
                  </div>
                )}
                {form.event === "process_exited" && (
                  <Field label={tr("終わり方", "How it ended")}>
                    <select value={form.fExit} onChange={(e) => set({ fExit: e.target.value as any })}>
                      <option value="">{tr("どちらでも", "Either")}</option>
                      <option value="success">{tr("正常終了", "Normal exit")}</option>
                      <option value="failure">{tr("異常終了", "Abnormal exit")}</option>
                    </select>
                  </Field>
                )}
                <div className="row row-wrap">
                  <Field label={tr("プロジェクト", "Project")}>
                    <select value={form.fProjectId} onChange={(e) => set({ fProjectId: e.target.value, fTaskId: "" })}>
                      <option value="">{tr("すべて", "All")}</option>
                      {(projects.data ?? []).map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.displayName}
                        </option>
                      ))}
                    </select>
                  </Field>
                  <Field label={tr("タスク", "Task")}>
                    <TaskSelect value={form.fTaskId} onChange={(v) => set({ fTaskId: v })} tasks={taskList} emptyLabel={tr("すべて", "All")} projectId={form.fProjectId || undefined} />
                  </Field>
                </div>
              </>
            )}
          </fieldset>

          <fieldset className="auto-block">
            <legend>{tr("動作", "Action")}</legend>
            <select value={kinds.includes(form.actionKind) ? form.actionKind : "notify"} onChange={(e) => set({ actionKind: e.target.value as ActionKind })} aria-label={tr("動作", "Action")}>
              {kinds.map((k) => (
                <option key={k} value={k}>
                  {ACTION_LABEL[k]}
                </option>
              ))}
            </select>
            {form.actionKind === "create_task" && kinds.includes("create_task") && (
              <>
                <Field label={tr("プロジェクト", "Project")}>
                  <select value={form.aProjectId} onChange={(e) => set({ aProjectId: e.target.value })}>
                    {form.aProjectId === "" && <option value="">{tr("選択", "Select")}</option>}
                    {(projects.data ?? []).map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.displayName}
                      </option>
                    ))}
                  </select>
                </Field>
                <Field
                  label={tr("頼むこと", "Request")}
                  hint={
                    watching
                      ? tr("PRごとにタスクを作り、この依頼にPRのURL・タイトルを足して最初のメッセージとして送ります。作業フォルダはプロジェクトの既定なので、ブランチを切り替えないよう頼んでおくと安全です", "Creates a task per PR and sends this request plus the PR's URL and title as the first message. The work folder is the project's default, so it's safer to ask it not to switch branches")
                      : tr("毎回新しいタスクを作り、この依頼を最初のメッセージとして送ります", "Creates a new task each time and sends this request as the first message")
                  }
                >
                  <textarea rows={4} value={form.prompt} onChange={(e) => set({ prompt: e.target.value })} placeholder={tr("依存関係の更新を確認する", "Check for dependency updates")} />
                </Field>
                <details className="advanced">
                  <summary>{tr("起動の設定", "Launch settings")}</summary>
                  <LaunchSelects value={form.launch} onChange={(launch) => set({ launch })} ctx={lctx} />
                </details>
              </>
            )}
            {(form.actionKind === "launch_task" || form.actionKind === "send_prompt") && kinds.includes(form.actionKind) && (
              <Field label={tr("タスク", "Task")}>
                <TaskSelect
                  value={form.aTaskId}
                  onChange={(v) => set({ aTaskId: v })}
                  tasks={taskList}
                  emptyLabel={taskRequired ? undefined : form.actionKind === "send_prompt" ? tr("イベントのセッション", "The event's session") : tr("イベントのタスク", "The event's task")}
                />
              </Field>
            )}
            {form.actionKind === "launch_task" && (
              <>
                <Field label={tr("頼むこと", "Request")} hint={tr("空ならタスクの内容を送ります", "Sends the task's content if empty")}>
                  <textarea rows={4} value={form.prompt} onChange={(e) => set({ prompt: e.target.value })} placeholder={tr("依存関係の更新を確認する", "Check for dependency updates")} />
                </Field>
                <Field label={tr("稼働中のとき", "If already running")}>
                  <select value={form.ifRunning} onChange={(e) => set({ ifRunning: e.target.value as any })}>
                    <option value="skip">{tr("何もしない", "Do nothing")}</option>
                    <option value="send">{tr("そのセッションへ送る", "Send to that session")}</option>
                    <option value="launch">{tr("もう1つ起動", "Launch another")}</option>
                  </select>
                </Field>
              </>
            )}
            {form.actionKind === "send_prompt" && kinds.includes("send_prompt") && (
              <Field label={tr("頼むこと", "Request")} hint={tr("応答の終わりが分かるセッション（今は Claude Code）が応答を終えたときだけ送ります", "Sent only when a session whose finished responses can be observed (currently Claude Code) has finished responding")}>
                <textarea rows={4} value={form.prompt} onChange={(e) => set({ prompt: e.target.value })} placeholder={tr("テストを実行して直す", "Run the tests and fix failures")} />
              </Field>
            )}
            {form.actionKind === "notify" && (
              <Field label={tr("本文", "Message")} hint={tr("空ならきっかけの内容", "Uses the trigger's content if empty")}>
                <input value={form.message} onChange={(e) => set({ message: e.target.value })} />
              </Field>
            )}
          </fieldset>

          <details className="advanced">
            <summary>{tr("上限", "Limits")}</summary>
            <div className="row row-wrap">
              {form.triggerKind === "event" && (
                <label className="small">
                  {tr("1セッション", "Per session")} <input type="number" min={1} max={20} value={form.maxPerRun} onChange={(e) => set({ maxPerRun: Number(e.target.value) })} style={{ width: 64 }} /> {tr("回", "times")}
                </label>
              )}
              <label className="small">
                {tr("1時間", "Per hour")} <input type="number" min={1} max={60} value={form.maxPerHour} onChange={(e) => set({ maxPerHour: Number(e.target.value) })} style={{ width: 64 }} /> {tr("回", "times")}
              </label>
            </div>
          </details>
        </div>
        <ErrorBox error={err} />
        <div className="row auto-actions">
          <Button variant="primary" onClick={save} disabled={!dirty} busyLabel={tr("保存中…", "Saving…")}>
            {id ? tr("保存", "Save") : tr("作成", "Create")}
          </Button>
          {id && (
            <Button
              onClick={runNow}
              disabled={dirty}
              title={dirty ? tr("保存してから実行してください", "Save before running") : watching ? tr("今すぐGitHubを確認し、新しい1件ごとに実行します", "Checks GitHub now and runs for each new item") : tr("条件に関係なく1回実行します", "Runs once regardless of conditions")}
              busyLabel={tr("実行中…", "Running…")}
            >
              {watching ? tr("今すぐ確認", "Check now") : tr("実行", "Run")}
            </Button>
          )}
          <span className="grow" />
          {id && (
            <Button variant="danger" onClick={remove}>
              {tr("削除", "Delete")}
            </Button>
          )}
        </div>
      </Card>
      {id && <Firings automationId={id} onOpenRun={(r) => navigate({ screen: "session", id: r })} />}
    </div>
  );
}

/** GitHub の最後の確認（DEC-20261208-scheduled-tasks-and-pr-checks） */
function PollStatus({ poll }: { poll: any }) {
  if (poll.ok) {
    return (
      <div className="small dim">
        {tr(<>最終確認 {fmtRelative(poll.at)} · レビュー依頼 {poll.count ?? 0}件</>, <>Last checked {fmtRelative(poll.at)} · {poll.count ?? 0} review requests</>)}
        {poll.deferred > 0 && tr(<> · 上限のため{poll.deferred}件は次の確認で実行</>, <> · {poll.deferred} wait for the next check (limit)</>)}
      </div>
    );
  }
  return (
    <div className="small" role="alert">
      <Pill tone="red">{tr("確認エラー", "Check failed")}</Pill> <span className="dim">{fmtRelative(poll.at)}</span> {poll.error}
    </div>
  );
}

function FiringRows({ rows, onOpenRun, showName }: { rows: any[]; onOpenRun: (runId: string) => void; showName?: boolean }) {
  return (
    <div className="listing auto-firings">
      {rows.map((f) => (
        <div key={f.id} className="auto-firing small">
          <span className="dim mono" title={fmtTime(f.firedAt)}>
            {fmtRelative(f.firedAt)}
          </span>
          <Pill tone={OUTCOME[f.outcome]?.tone ?? "muted"}>{OUTCOME[f.outcome]?.label ?? f.outcome}</Pill>
          <span className="grow">
            {showName && <b>{f.automationName} · </b>}
            {f.detail}
            {f.message && <span className="dim"> — {f.message}</span>}
          </span>
          {f.runId && (
            <Button size="sm" onClick={() => onOpenRun(f.runId)}>
              {tr("開く", "Open")}
            </Button>
          )}
        </div>
      ))}
    </div>
  );
}

function Firings({ automationId, onOpenRun }: { automationId: string; onOpenRun: (runId: string) => void }) {
  const q = useQuery(["automations"], () => call<any[]>("automation_firings", { filter: { automationId, limit: 50 } }), [automationId]);
  return (
    <Card title={tr("記録", "Log")}>
      <ErrorBox error={q.error} onRetry={q.reload} />
      {q.data && q.data.length === 0 && <div className="dim small">{tr("なし", "None")}</div>}
      <FiringRows rows={q.data ?? []} onOpenRun={onOpenRun} />
    </Card>
  );
}

function RecentFirings() {
  const navigate = useUi((s) => s.navigate);
  const q = useQuery(["automations"], () => call<any[]>("automation_firings", { filter: { limit: 30 } }), []);
  // まだ何も実行していなければ何も出さない（左の一覧・空の案内と二重にしない。DEC-20261128-stress-free-usability）
  if (q.data && q.data.length === 0) return null;
  return (
    <Card title={tr("最近の実行", "Recent runs")}>
      <ErrorBox error={q.error} onRetry={q.reload} />
      <FiringRows rows={q.data ?? []} onOpenRun={(r) => navigate({ screen: "session", id: r })} showName />
    </Card>
  );
}
