// タスク詳細：計画（DEC-20261212-live-work-plan）・プレイブック（DEC-20261216-playbooks）・依頼文・アーカイブ（DEC-20261127-archive-instead-of-status）・成果物リンク・関連セッション・ブックマーク（DEC-20261218-chat-bookmarks）・作業開始。
import { useEffect, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { notifyOnFail } from "../../shared/notify";
import { useQuery } from "../../shared/api/useQuery";
import { useUi, type LaunchInitial } from "../../app/navigation/store";
import { askDiscard } from "../../shared/confirm";
import { useDrafts } from "../../shared/drafts";
import { Button, Card, Empty, ErrorBox, Field, Loading, Pill, StatusDot } from "../../shared/ui";
import { PageHead } from "../../app/window/PageHead";
import { ADAPTER, effectiveActivity, fmtDuration, fmtTime } from "../../shared/format";
import { LaunchDialog } from "../projects/LaunchDialog";
import { useWorkspace, wsApply } from "../workspace/store";
import { updateTaskViews } from "../workspace/layout";
import type { PaneCtx } from "../workspace/PaneTools";
import { ViewOpenMenu } from "../workspace/ViewOpenMenu";
import { taskDraft, type TaskDraft } from "./taskDraft";
import { TaskArchiveActions } from "./TaskArchive";
import { tr } from "../../shared/i18n";
import { LaunchSelects, useLaunchContext } from "../projects/LaunchFields";
import { FavoriteToggle } from "./FavoriteToggle";
import { EMPTY_LAUNCH, launchPatch } from "./taskLaunch";
import { ExecutionPanel, TaskAsk, useExecution } from "../executions/ExecutionPanel";
import { TalkSheet } from "../executions/WorkSheet";
import { FINISHED, managedSessions, sessionRoles } from "../executions/model";
import { TaskPlan } from "../sessions/activity/RunGuidance";
import { bookmarkLabel, useBookmarkJump, useBookmarks } from "../sessions/chat/bookmarks";

export function TaskDetail({ id, paneId, ctx }: { id: string; paneId?: string; ctx?: PaneCtx }) {
  const navigate = useUi((s) => s.navigate);
  const toast = useUi((s) => s.toast);
  const q = useQuery(["tasks", "runs", "sessions"], () => call<any>("task_get", { id }), [id]);
  const draftKey = paneId ?? `task:${id}`;
  const edit = useWorkspace((s) => s.taskDrafts[draftKey]);
  const putDraft = useWorkspace((s) => s.setTaskDraft);
  const setEdit = (draft: TaskDraft) => putDraft(draftKey, { ...draft, dirty: true });
  const [saving, setSaving] = useState(false);
  const project = useQuery(["projects"], () => (q.data?.projectId ? call<any>("project_get", { id: q.data.projectId }) : Promise.resolve(null)), [q.data?.projectId]);
  // 以前の書きかけ（launch がない）は既定として扱う
  const lctx = useLaunchContext(edit?.launch ?? EMPTY_LAUNCH, project.data);
  // 任せた作業（DEC-20261226-hand-off）：決める画面を一番上に、進み具合をその下に出す
  const work = useExecution(id);
  const managed = managedSessions(work.rows);
  const roles = sessionRoles(work.e);
  // まとめ役・担当の会話は、移らずにこの画面へ重ねて見せる（DEC-20261226-work-sheet）
  const [talk, setTalk] = useState<string | null>(null);
  const working = work.rows.some((r) => !FINISHED.includes(r.state));
  const [launch, setLaunch] = useState<null | { resumeSessionId?: string; unitId?: string; initial?: LaunchInitial }>(null);
  const takePendingLaunch = useUi((s) => s.takePendingLaunch);
  // 同じタスクを表示したまま頼まれたときも開く（画面の操作。DEC-20261129-assistant-screen-control）
  const pendingLaunch = useUi((s) => s.pendingLaunchTaskId === id);
  useEffect(() => {
    // 設定（CLI診断）から「元の作業へ戻る」で戻ったときは、起動ダイアログを開き直す
    // 「新しい作業」で作った直後は、作ったテーマを起動先の既定にする
    if (paneId) return;
    const p = takePendingLaunch(id);
    if (p) setLaunch({ ...(p.unitId ? { unitId: p.unitId } : {}), ...(p.initial ? { initial: p.initial } : {}) });
  }, [id, paneId, takePendingLaunch, pendingLaunch]);
  useEffect(() => {
    if (q.data?.id !== id) return;
    wsApply((ws) => updateTaskViews(ws, { type: "task", taskId: id, label: q.data.title, projectId: q.data.projectId, projectName: q.data.projectName }));
    if (!useWorkspace.getState().taskDrafts[draftKey]?.dirty) putDraft(draftKey, taskDraft(q.data));
  }, [q.data, id, draftKey, putDraft]);
  if (q.error) return <div className="content"><ErrorBox error={q.error} onRetry={q.reload} /></div>;
  if (q.data?.id !== id || !edit) return <div className="content"><Loading /></div>;
  const t = q.data;
  const save = async (patch: any) => {
    setSaving(true);
    try {
      const saved = await call<any>("task_update", { id, expectedRevision: edit.baseRevision, patch });
      const current = useWorkspace.getState().taskDrafts[draftKey];
      // 保存を待つ間の追加編集は残し、次回保存のrevisionだけ更新する。
      if (current) putDraft(draftKey, current === edit ? taskDraft(saved) : { ...current, baseRevision: saved.revision });
      q.reload();
      toast("success", tr("保存しました", "Saved"));
    } catch (e) {
      toast("error", errorMessage(e));
      q.reload();
    } finally {
      setSaving(false);
    }
  };
  // セッション単位にまとめる（同じセッションのrun=resume）
  const sessions: Record<string, any[]> = {};
  for (const r of t.sessions ?? []) (sessions[r.sessionId] ??= []).push(r);
  // アーカイブと一緒に片付けられる作業フォルダ（最新のセッションのテーマ）
  const latestRun: any = [...(t.sessions ?? [])].sort((a: any, b: any) => String(b.startedAt).localeCompare(String(a.startedAt)))[0] ?? null;
  const latestUnit: string | null = latestRun?.unitId ?? null;
  return (
    <div className="run-stage">
      <div className="content" inert={!!talk}>
        <PageHead>
          {/* 名前はタブ（分割時はペインの見出し）と「タスク名」の欄に出ているので、見出しは読み上げ用だけにする（DEC-20261204-single-header-row） */}
          <h1 className="sr-only">{t.title}</h1>
          <div className="page-meta">
            <a href="#" onClick={(e) => { e.preventDefault(); navigate({ screen: "project", id: t.projectId }); }}>
              {t.projectName}
            </a>
          </div>
          <TaskArchiveActions taskId={id} task={t} unitId={latestUnit} showTitle={false} size="md" />
          <FavoriteToggle taskId={id} on={!!t.favoriteAt} className="fav-toggle-md" />
          <ViewOpenMenu size="md" label={tr("開く", "Open")} view={{ type: "task", taskId: id, label: t.title, projectId: t.projectId, projectName: t.projectName }} from={ctx} />
          <Button onClick={() => useUi.getState().openNewAutomation(id)} title={tr("このタスクを定時に起動する、応答が終わったら続きを頼む、など", "For example, start this task on a schedule, or send a follow-up when a response finishes")}>
            {tr("自動化", "Automation")}
          </Button>
          <Button variant={working ? "secondary" : "primary"} icon="play" title={working ? tr("任せた作業とは別に、新しい会話を始めます", "Starts a new conversation, separate from the work in progress") : undefined} onClick={() => setLaunch({})}>
            {tr("開始", "Start")}
          </Button>
        </PageHead>
        {edit.dirty && <div className="notice small"><Pill tone="amber">{tr("未保存", "Unsaved")}</Pill>{edit.baseRevision !== t.revision && <> <Pill tone="red">{tr("別の画面で更新", "Updated elsewhere")}</Pill> <button className="btn btn-sm" title={tr("編集中の内容は消えます", "Your edits will be lost")} onClick={async () => { if (await askDiscard(t.title)) putDraft(draftKey, taskDraft(t)); }}>{tr("読み直す", "Reload")}</button></>}</div>}
        <TaskAsk x={work} onTalk={setTalk} />
        <div className="grid grid-main-side">
          <div>
            <ExecutionPanel x={work} onTalk={setTalk} />
            {/* 任せた作業の会話では、進み具合が計画の代わりになる */}
            {latestRun?.unitId && !roles.has(latestRun.sessionId) && <TaskPlan runId={latestRun.runId} />}
            <Card title={tr("セッション", "Sessions")} actions={<span className="dim small">{Object.keys(sessions).length}</span>}>
              {Object.keys(sessions).length === 0 ? (
                <Empty title={tr("セッションなし", "No sessions")} />
              ) : (
                Object.entries(sessions).map(([sid, runs]) => {
                  const latest = runs[0];
                  const canResume = !managed.has(sid) && !!latest.features?.resume && !runs.some((r) => ["running", "starting", "stopping"].includes(r.processState));
                  return (
                    <div key={sid} className="attn" style={{ background: "var(--panel-2)" }}>
                      <div className="row">
                        <b>{roles.get(sid) ?? ADAPTER[latest.adapter]}</b>
                        {roles.has(sid) && <span className="dim small">{ADAPTER[latest.adapter]}</span>}
                        <span className="dim small">{fmtTime(runs[runs.length - 1].startedAt)}{runs.length > 1 ? ` ×${runs.length}` : ""}</span>
                        <div className="spacer" />
                        {canResume && (
                          <Button size="sm" onClick={() => setLaunch({ resumeSessionId: sid })} title={tr("同じ会話を再開して、新しく起動します", "Resumes the same conversation in a new launch")}>
                            {tr("再開", "Resume")}
                          </Button>
                        )}
                      </div>
                      {runs.map((r) => {
                        const a = effectiveActivity(r.processState, r.activityState);
                        return (
                          <div key={r.runId} className="row small" style={{ padding: "4px 0", cursor: "pointer" }} onClick={() => navigate({ screen: "session", id: r.runId })}>
                            <StatusDot tone={r.openApprovals > 0 ? "amber" : a.tone} />
                            <span>{r.openApprovals > 0 ? tr("承認待ち", "Needs approval") : a.label}</span>
                            <span className="dim ellipsis" title={r.branch ?? undefined}>{r.unitSlug ?? r.worktreeBranch ?? r.branch ?? ""}</span>
                            <span className="dim">{fmtDuration(r.startedAt, r.endedAt)}</span>
                            <div className="spacer" />
                            <span onClick={(e) => e.stopPropagation()}><ViewOpenMenu label={tr("変更", "Changes")} view={{ type: "changes", target: `run:${r.runId}`, label: t.title, projectId: t.projectId, projectName: t.projectName }} from={ctx} /></span>
                          </div>
                        );
                      })}
                    </div>
                  );
                })
              )}
            </Card>
            <TaskBookmarks taskId={id} />
          </div>
          <div>
            <Card title={tr("タスク", "Task")}>
              <Field label={tr("タスク名", "Task name")}>
                <input value={edit.title} onChange={(e) => setEdit({ ...edit, title: e.target.value })} />
              </Field>
              <Field label={tr("頼むこと", "Request")} hint={tr("開始時に最初のメッセージとして送ります", "Sent as the first message when you start")}>
                <textarea rows={4} value={edit.objective} onChange={(e) => setEdit({ ...edit, objective: e.target.value })} />
              </Field>
              <Field label={tr("成果物リンク", "Deliverable links")} hint={tr("1行に1つ（http / https）", "One per line (http / https)")}>
                <textarea rows={2} value={edit.links} onChange={(e) => setEdit({ ...edit, links: e.target.value })} />
              </Field>
              {/* 起動の設定（DEC-20261205-task-agent-model-mode）：「開始」で使う。会話の再開は起動時の設定のまま */}
              <LaunchSelects value={edit.launch ?? EMPTY_LAUNCH} onChange={(launch) => setEdit({ ...edit, launch })} ctx={lctx} />
              <Button
                variant="primary"
                disabled={saving || !edit.dirty}
                onClick={() =>
                  save({
                    title: edit.title,
                    objective: edit.objective,
                    artifactLinks: edit.links.split("\n").map((s: string) => s.trim()).filter(Boolean).map((url: string) => ({ url })),
                    launch: launchPatch(edit.launch ?? EMPTY_LAUNCH, lctx.codex),
                  })
                }
              >
                {saving ? tr("保存中…", "Saving…") : tr("保存", "Save")}
              </Button>
              {(t.artifactLinks ?? []).length > 0 && (
                <div className="col" style={{ marginTop: 10 }}>
                  {t.artifactLinks.map((l: any) => (
                    <a key={l.url} href="#" onClick={(e) => { e.preventDefault(); void notifyOnFail(call("open_external", { url: l.url })); }}>
                      {l.url}
                    </a>
                  ))}
                </div>
              )}
            </Card>
            {t.playbook && work.rows.length === 0 && <TaskPlaybook p={t.playbook} />}
          </div>
        </div>
      </div>
      {talk && <TalkSheet key={talk} runId={talk} e={work.e} focused={ctx?.focused ?? true} onClose={() => setTalk(null)} />}
      {launch && <LaunchDialog task={t} resumeSessionId={launch.resumeSessionId} defaultUnitId={launch.unitId} initial={launch.initial} onClose={() => setLaunch(null)} />}
    </div>
  );
}

/** 作成時に写したプレイブック（DEC-20261216-playbooks）。後でプレイブックを直しても、ここは変わらない */
function TaskPlaybook({ p }: { p: any }) {
  const navigate = useUi((s) => s.navigate);
  const open = () => {
    useDrafts.getState().setView("playbooks.sel", p.id);
    navigate({ screen: "playbooks" });
  };
  return (
    <Card
      title={tr("プレイブック", "Playbook")}
      actions={
        <Button size="sm" variant="ghost" onClick={open} title={tr("ライブラリで開きます（今の版）", "Opens it in the Library (current revision)")}>
          {p.name}
        </Button>
      }
    >
      <div className="dim small" style={{ marginBottom: 6 }}>
        {tr(`作成時の工程（r${p.revision}）。初めて作業フォルダで起動したときに、計画の「残り」に入ります`, `Steps when created (r${p.revision}). They go into the plan's “Next” on the first launch in a working folder`)}
      </div>
      <ol className="small" style={{ margin: 0, paddingLeft: 20 }}>
        {(p.steps ?? []).map((s: any, i: number) => (
          <li key={i}>
            {s.text || s.skill}
            {s.skill && <span className="dim"> · {tr(`スキル ${s.skill}`, `skill ${s.skill}`)}</span>}
            {s.doneWhen && <span className="dim"> · {tr(`終わり: ${s.doneWhen}`, `done when: ${s.doneWhen}`)}</span>}
          </li>
        ))}
      </ol>
      {p.doneWhen && <div className="small" style={{ marginTop: 6 }}>{tr(`全体の終わり: ${p.doneWhen}`, `Done when: ${p.doneWhen}`)}</div>}
    </Card>
  );
}

/** このタスクの全会話のブックマーク（DEC-20261218-chat-bookmarks）。押すとその会話を開き、その発言へ飛ぶ。1件もなければ出さない */
function TaskBookmarks({ taskId }: { taskId: string }) {
  const navigate = useUi((s) => s.navigate);
  const { list } = useBookmarks({ taskId });
  if (list.length === 0) return null;
  return (
    <Card title={tr("ブックマーク", "Bookmarks")} actions={<span className="dim small">{list.length}</span>}>
      {list.map((b) => (
        <div
          key={b.id}
          className="row small task-bookmark"
          role="button"
          tabIndex={0}
          title={tr("会話を開いて、この発言へ移ります", "Opens the conversation and goes to this message")}
          onClick={() => {
            if (!b.runId) return;
            useBookmarkJump.getState().request(b.runId, b.itemId);
            navigate({ screen: "session", id: b.runId });
          }}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || !b.runId) return;
            useBookmarkJump.getState().request(b.runId, b.itemId);
            navigate({ screen: "session", id: b.runId });
          }}
        >
          <span className="dim">{b.role === "user" ? tr("自分", "You") : "AI"}</span>
          <span className="ellipsis grow">{bookmarkLabel(b)}</span>
          {b.sessionTitle && <span className="dim ellipsis">{b.sessionTitle}</span>}
          {b.itemTs && <span className="dim">{fmtTime(b.itemTs)}</span>}
        </div>
      ))}
    </Card>
  );
}
