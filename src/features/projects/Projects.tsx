// S02 プロジェクトとタスク。
import { useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useViewState } from "../../shared/drafts";
import { ProjectFiles } from "./ProjectFiles";
import { ProjectEditor } from "./ProjectEditor";
import { isProjectEditor, type EditorInfo } from "./editorPlaces";
import { discardShell } from "../workspace/actions";
import { useWorkspace } from "../workspace/store";
import { locateShell } from "../workspace/layout";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { Branch, Button, Card, Empty, ErrorBox, Field, Loading, Modal, Pill, Tabs } from "../../shared/ui";
import { PageHead } from "../../app/window/PageHead";
import { fmtRelative } from "../../shared/format";
import { WorktreePanel } from "./WorktreePanel";
import { IssuesPanel } from "./IssuesPanel";
import { CreateUnit, UnitPanel } from "./UnitPanel";
import { slugFromName } from "./projectDraft";
import { CreateProject, ProjectRepoSettings, StartFromFolder } from "./ProjectRepos";
import { OpenInMenu } from "../workspace/PaneTools";
import { ViewOpenMenu } from "../workspace/ViewOpenMenu";
import { plural, tr } from "../../shared/i18n";
import { ContextPanel } from "../context/ContextPanel";
import { toastError } from "../../shared/notify";

export function Projects() {
  const navigate = useUi((s) => s.navigate);
  const [showArchived, setShowArchived] = useState(false);
  const q = useQuery(["projects", "tasks", "runs"], () => call<any[]>("project_list", { includeArchived: showArchived }), [showArchived]);
  const [creatingProject, setCreatingProject] = useState(false);
  const register = () => setCreatingProject(true);
  return (
    <div className="content">
      <PageHead>
        <h1 className="sr-only">{tr("プロジェクト", "Projects")}</h1>
        <label className="toggle small">
          <input type="checkbox" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} /> {tr("アーカイブ済み", "Archived")}
        </label>
        <Button variant="primary" icon="plus" onClick={register}>
          {tr("作成", "Create")}
        </Button>
      </PageHead>
      {creatingProject && <CreateProject onClose={() => setCreatingProject(false)} onCreated={(p) => navigate({ screen: "project", id: p.id })} />}
      <ErrorBox error={q.error} onRetry={q.reload} />
      {q.loading && !q.data && <Loading />}
      {q.data && q.data.length === 0 && (
        <Card>
          <Empty title={tr("プロジェクトなし", "No projects")} action={<StartFromFolder />} />
        </Card>
      )}
      {q.data && q.data.length > 0 && (
        <Card>
          <table className="tbl">
            <thead>
              <tr>
                <th>{tr("名前", "Name")}</th>
                <th>{tr("フォルダ", "Folder")}</th>
                <th>{tr("リポジトリ", "Repositories")}</th>
                <th className="num" title={tr("アーカイブしていないタスク", "Tasks that aren't archived")}>{tr("タスク", "Tasks")}</th>
                <th className="num" title={tr("AIの作業が止まっているタスク", "Tasks where the AI has stopped working")}>{tr("レビュー待ち", "Needs review")}</th>
                <th className="num">{tr("稼働中", "Running")}</th>
              </tr>
            </thead>
            <tbody>
              {q.data.map((p) => (
                <tr key={p.id} className="click" onClick={() => navigate({ screen: "project", id: p.id })}>
                  <td>
                    <b>{p.displayName}</b> {p.archivedAt && <Pill>{tr("アーカイブ済み", "Archived")}</Pill>} {!p.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
                    <div className="row row-wrap">
                      {(p.tags ?? []).map((t: string) => (
                        <Pill key={t}>{t}</Pill>
                      ))}
                    </div>
                  </td>
                  <td className="mono dim ellipsis" style={{ maxWidth: 260 }} title={p.homeUnit ? tr(`作業フォルダ ${p.homeUnit.displayPath}`, `Working folder ${p.homeUnit.displayPath}`) : undefined}>
                    {p.homeUnit?.displayPath ?? p.displayPath ?? <span className="dim">—</span>}
                  </td>
                  <td className="ellipsis" style={{ maxWidth: 280 }} title={(p.repos ?? []).map((r: any) => r.repo).join("\n")}>
                    {(p.repos ?? []).length === 0 ? <span className="dim">—</span> : <span className="dim">{p.repos.map((r: any) => r.folder).join(tr("・", " · "))}</span>}
                  </td>
                  <td className="num">{p.openTasks}</td>
                  <td className="num">{p.reviewTasks}</td>
                  <td className="num">{p.liveRuns}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
      )}
    </div>
  );
}

export function ProjectDetail({ id }: { id: string }) {
  const openNewWork = useUi((st) => st.openNewWork);
  const navigate = useUi((s) => s.navigate);
  const selectProject = useUi((s) => s.selectProject);
  // ファイルを開いて戻ったときに、同じタブへ戻る
  const [tab, setTab] = useViewState<"tasks" | "issues" | "files" | "editor" | "worktrees" | "units" | "context" | "settings">(`project.${id}.tab`, "tasks");
  // アーカイブしたタスクも出す（DEC-20261127-archive-instead-of-status）
  const [showArchived, setShowArchived] = useState(false);
  const [creatingUnit, setCreatingUnit] = useState(false);
  // タブを押してエディタを開こうとしているプロジェクト
  const [editorAsked, setEditorAsked] = useState<string | null>(null);
  const shells = useQuery(["shells"], () => call<EditorInfo[]>("shell_list", { ids: null }), []);
  const editorLive = (shells.data ?? []).some((s) => s.live && isProjectEditor(s, id));
  const p = useQuery(["projects", "worktrees"], () => call<any>("project_get", { id }), [id]);
  const tasks = useQuery(["tasks", "runs", "attention"], () => call<any[]>("task_list", { filter: { projectId: id, archived: showArchived ? "all" : false } }), [id, showArchived]);
  if (p.error) return <div className="content"><ErrorBox error={p.error} onRetry={p.reload} /></div>;
  if (!p.data) return <div className="content"><Loading /></div>;
  const proj = p.data;
  const repos: any[] = proj.repos ?? [];
  const multi = repos.length >= 2;
  const hasFolder = !!(proj.displayPath || proj.gitRoot);
  // 既定の作業フォルダ（DEC-20261203-read-only-main-clone）。あれば外部アプリ・変更はそこを対象にする
  const home: any = proj.homeUnit ?? null;
  const openTarget = home ? `unit:${home.id}` : `project:${id}`;
  const newTask = () => {
    selectProject(id);
    openNewWork(id);
  };
  return (
    <div className={`content ${tab === "editor" ? "content-editor" : ""}`}>
      <PageHead>
        {/* 名前はタブ（分割時はペインの見出し）に出ているので、見出しは読み上げ用だけにする（DEC-20261204-single-header-row） */}
        <h1 className="sr-only">{proj.displayName}</h1>
        <div className="page-meta">
          {home && (
            <span title={tr("このプロジェクトの作業フォルダ（git worktree）。起動・新しい作業はここで行います", "This project's working folder (git worktrees). Sessions and new work run here")}>
              <span className="mono" title={home.displayPath}>{home.displayPath}</span> {home.branchSummary && <Branch>{home.branchSummary}</Branch>} {!home.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
            </span>
          )}
          {hasFolder && !home && <span className="mono dim" title={proj.displayPath ?? proj.gitRoot}>{proj.displayPath ?? proj.gitRoot}</span>}
          {proj.git && !home && (
            <span title={tr(`ステージ済み ${proj.git.staged}・未ステージ ${proj.git.unstaged}・未追跡 ${proj.git.untracked}`, `Staged ${proj.git.staged} · unstaged ${proj.git.unstaged} · untracked ${proj.git.untracked}`)}>
              <Branch>{proj.git.branch ?? "detached"}</Branch>
              {proj.git.staged + proj.git.unstaged + proj.git.untracked > 0 && <span className="amber"> ±{proj.git.staged + proj.git.unstaged + proj.git.untracked}</span>}
            </span>
          )}
          {multi && <span title={repos.map((r) => r.repo).join("\n")}>{tr(<>{repos.length} リポジトリ</>, <>{plural(repos.length, "repository", "repositories")}</>)}</span>}
          {repos.length === 0 && <Pill>{tr("リポジトリなし", "No repositories")}</Pill>}
          {(proj.unaddedRepos ?? []).length > 0 && <Pill tone="amber" title={proj.unaddedRepos.map((u: any) => u.repo).join("\n")}>{tr(<>未追加 {proj.unaddedRepos.length}</>, <>Not added {proj.unaddedRepos.length}</>)}</Pill>}
          {!proj.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
        </div>
        {(hasFolder || home) && <OpenInMenu target={openTarget} />}
        {repos.length > 0 && <ViewOpenMenu size="md" label={tr("変更", "Changes")} view={{ type: "changes", target: openTarget, label: home ? tr(`作業フォルダ ${home.slug}`, `Working folder ${home.slug}`) : proj.displayName, projectId: id, projectName: proj.displayName }} />}
        <Button
          variant="primary"
          onClick={newTask}
          disabled={!!proj.archivedAt}
          title={tr("新しい作業 (⌘N)", "New work (⌘N)")}
        >
          {tr("新しい作業", "New work")}
        </Button>
      </PageHead>
      {proj.archivedAt && (
        <div className="notice small row row-wrap" style={{ marginBottom: 8 }}>
          <span className="grow">{tr("アーカイブしたプロジェクトです。戻すまで、起動・新しい作業・ファイルは使えません。フォルダ・Git・タスクの履歴は残っています", "This project is archived. Until you restore it, starting sessions, new work, and files are unavailable. The folder, Git data, and task history are kept")}</span>
          <RestoreProject id={proj.id} size="sm" onRestored={p.reload} />
        </div>
      )}
      {tab !== "editor" && !home && repos.length > 0 && proj.kind === "normal" && !proj.archivedAt && (
        <div className="notice notice-amber small row row-wrap" style={{ marginBottom: 8 }}>
          <span className="grow">
            {proj.unitCount > 0
              ? tr("既定の作業フォルダがありません。「作業フォルダ」タブで既定にするものを選ぶか、新しく作ってください。選ぶまでは本線のクローンで起動します", "No default working folder. Choose one in the Working folders tab or create one. Until then, sessions start in the main clones")
              : tr("本線のクローンを直接使っています。変更は作業フォルダで行うため、このプロジェクトの作業フォルダを作ってください", "This project uses the main clones directly. Changes belong in a working folder, so create one for this project")}
          </span>
          {proj.unitCount > 0 && (
            <Button size="sm" onClick={() => setTab("units")}>
              {tr("作業フォルダを見る", "See working folders")}
            </Button>
          )}
          <Button size="sm" icon="plus" onClick={() => setCreatingUnit(true)}>
            {tr("作業フォルダを作成", "Create working folder")}
          </Button>
        </div>
      )}
      {creatingUnit && <CreateUnit projectId={id} defaultSlug={slugFromName(proj.displayName)} homeDefault onClose={() => setCreatingUnit(false)} onCreated={() => p.reload()} />}
      <Tabs
        value={tab}
        onChange={(t) => {
          if (t === "editor") setEditorAsked(id);
          setTab(t);
        }}
        tabs={[
          { id: "tasks", label: tr("タスク", "Tasks") },
          { id: "issues", label: tr("課題", "Issues") },
          { id: "files", label: tr("ファイル", "Files") },
          { id: "editor", label: editorLive ? <span title={tr("エディタが動いています", "The editor is running")}>{tr("エディタ ●", "Editor ●")}</span> : tr("エディタ", "Editor") },
          // 作業フォルダは「新しい作業」の方式に一本化（DEC-20261128-prune-weak-features）。以前の方式のものが残っていれば別のタブで見せる
          ...(repos.length > 0 ? [{ id: "units" as const, label: tr("作業フォルダ", "Working folders") }] : []),
          ...(proj.worktreeCount > 0 ? [{ id: "worktrees" as const, label: tr("旧作業フォルダ", "Old working folders") }] : []),
          // 指示ファイルの大きさと見直し（DEC-20261205-instruction-file-diagnosis）
          { id: "context", label: tr("文脈", "Context") },
          { id: "settings", label: tr("設定", "Settings") },
        ]}
      />
      {tab === "tasks" && (
        <Card
          actions={
            <>
              <label className="toggle small">
                <input type="checkbox" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} /> {tr("アーカイブ済み", "Archived")}
              </label>
              <Button size="sm" onClick={newTask} disabled={!!proj.archivedAt}>
                {tr("新しい作業", "New work")}
              </Button>
            </>
          }
        >
          {(tasks.data ?? []).length === 0 ? (
            <Empty title={tr("タスクなし", "No tasks")} action={<Button onClick={newTask}>{tr("新しい作業", "New work")}</Button>} />
          ) : (
            <table className="tbl">
              <thead>
                <tr>
                  <th>{tr("タスク名", "Task name")}</th>
                  <th className="num">{tr("セッション", "Sessions")}</th>
                  <th>{tr("状況", "Status")}</th>
                  <th>{tr("更新", "Updated")}</th>
                </tr>
              </thead>
              <tbody>
                {(tasks.data ?? []).map((t) => (
                  <tr key={t.id} className={`click ${t.archivedAt ? "dim" : ""}`} onClick={() => navigate({ screen: "task", id: t.id })}>
                    <td>
                      {t.title} {t.archivedAt && <Pill tone="muted">{tr("アーカイブ済み", "Archived")}</Pill>}
                    </td>
                    <td className="num">{t.sessionCount}</td>
                    <td>
                      {t.openAttention > 0 && <Pill tone="amber">{tr(<>対応待ち {t.openAttention}</>, <>Attention {t.openAttention}</>)}</Pill>} {t.liveRuns > 0 && <Pill tone="teal">{tr(<>稼働中 {t.liveRuns}</>, <>Running {t.liveRuns}</>)}</Pill>}
                    </td>
                    <td className="dim">{fmtRelative(t.updatedAt)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </Card>
      )}
      {tab === "worktrees" && <WorktreePanel projectId={id} hasGit={!!proj.gitRoot} />}
      {tab === "units" && <UnitPanel projectId={id} projectName={proj.displayName} />}
      {tab === "issues" && <IssuesPanel projectId={id} />}
      {tab === "files" && <ProjectFiles key={id} projectId={id} />}
      {tab === "context" && <ContextPanel key={id} projectId={id} />}
      {tab === "editor" && <ProjectEditor key={id} projectId={id} shells={shells} autoStart={editorAsked === id} onStarted={() => setEditorAsked(null)} />}
      {tab === "settings" && (
        <>
          <ProjectRepoSettings proj={proj} onChanged={p.reload} />
          <ProjectSettings proj={proj} onSaved={p.reload} />
        </>
      )}
    </div>
  );
}

function ProjectSettings({ proj, onSaved }: { proj: any; onSaved: () => void }) {
  const toast = useUi((s) => s.toast);
  const navigate = useUi((s) => s.navigate);
  const [name, setName] = useState(proj.displayName);
  const [tags, setTags] = useState((proj.tags ?? []).join(", "));
  const [adapter, setAdapter] = useState(proj.defaultAdapter ?? "");
  const [profileId, setProfileId] = useState(proj.defaultProfileId ?? "");
  const profiles = useQuery(["profiles"], () => call<any[]>("profile_list"), []);
  const [confirmArchive, setConfirmArchive] = useState(false);
  return (
    <Card title={tr("基本", "Basics")}>
      <Field label={tr("表示名", "Display name")}>
        <input value={name} onChange={(e) => setName(e.target.value)} />
      </Field>
      <Field label={tr("タグ", "Tags")} hint={tr("カンマ区切り", "Comma-separated")}>
        <input value={tags} onChange={(e) => setTags(e.target.value)} />
      </Field>
      <Field label={tr("既定のCLI", "Default CLI")}>
        <select value={adapter} onChange={(e) => setAdapter(e.target.value)}>
          <option value="">{tr("未設定", "Not set")}</option>
          <option value="claude_code">Claude Code</option>
          <option value="codex">Codex</option>
        </select>
      </Field>
      <Field label={tr("既定のエージェント", "Default agent")}>
        <select value={profileId} onChange={(e) => setProfileId(e.target.value)}>
          <option value="">{tr("なし", "None")}</option>
          {(profiles.data ?? []).map((p) => (
            <option key={p.id} value={p.id}>
              {p.config?.icon ? `${p.config.icon} ` : ""}
              {p.name}
            </option>
          ))}
        </select>
      </Field>
      <div className="row">
        <Button
          variant="primary"
          onClick={async () => {
            try {
              await call("project_update", {
                id: proj.id,
                expectedRevision: proj.revision,
                patch: { displayName: name, tags: tags.split(",").map((s: string) => s.trim()).filter(Boolean), defaultAdapter: adapter || null, defaultProfileId: profileId || null },
              });
              toast("success", tr("保存しました", "Saved"));
              onSaved();
            } catch (e) {
              toast("error", errorMessage(e));
            }
          }}
        >
          {tr("保存", "Save")}
        </Button>
        <div className="spacer" />
        {proj.archivedAt ? (
          <RestoreProject id={proj.id} onRestored={onSaved} />
        ) : (
          <Button variant="danger" onClick={() => setConfirmArchive(true)}>
            {tr("アーカイブ", "Archive")}
          </Button>
        )}
      </div>
      {confirmArchive && (
        <Modal
          title={tr("アーカイブしますか？", "Archive this project?")}
          onClose={() => setConfirmArchive(false)}
          footer={
            <>
              <Button onClick={() => setConfirmArchive(false)}>{tr("キャンセル", "Cancel")}</Button>
              <Button
                variant="danger"
                onClick={async () => {
                  try {
                    // ワークスペースにないエディタは、アーカイブすると見えなくなるので先に終える
                    const ws = useWorkspace.getState().ws;
                    const own = (await call<EditorInfo[]>("shell_list", { ids: null })).filter((s) => isProjectEditor(s, proj.id) && !locateShell(ws, s.id));
                    if (own.some((s) => s.live && s.busy)) {
                      toast("error", tr("「エディタ」タブに未保存の編集があります。保存するか終了してからアーカイブしてください", "The Editor tab has unsaved changes. Save or quit it before archiving"));
                      return;
                    }
                    await call("project_archive", { id: proj.id });
                    own.forEach((s) => discardShell(s.id));
                    toast("success", tr("アーカイブしました（フォルダは変更していません）。プロジェクトの一覧の「アーカイブ済み」から戻せます", "Archived (the folder is unchanged). You can restore it from Archived in the project list"));
                    navigate({ screen: "projects" });
                  } catch (e) {
                    toast("error", errorMessage(e));
                  }
                }}
              >
                {tr("アーカイブ", "Archive")}
              </Button>
            </>
          }
        >
          <p>{tr("一覧・起動・ファイルの対象から外します。フォルダ・ファイル・Git・タスクの履歴は残り、あとで戻せます。", "It's removed from lists, sessions, and files. The folder, files, Git data, and task history are kept, and you can restore it later.")}</p>
        </Modal>
      )}
    </Card>
  );
}

/** アーカイブしたプロジェクトを戻す（DEC-20261213-archive-projects） */
function RestoreProject({ id, size, onRestored }: { id: string; size?: "sm"; onRestored: () => void }) {
  const toast = useUi((s) => s.toast);
  const [busy, setBusy] = useState(false);
  return (
    <Button
      size={size}
      disabled={busy}
      onClick={async () => {
        setBusy(true);
        try {
          await call("project_restore", { id });
          toast("success", tr("プロジェクトを戻しました", "Project restored"));
          onRestored();
        } catch (e) {
          toastError(e);
        } finally {
          setBusy(false);
        }
      }}
    >
      {tr("戻す", "Restore")}
    </Button>
  );
}
