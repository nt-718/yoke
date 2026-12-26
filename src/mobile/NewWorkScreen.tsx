// スマホから新しい作業を始める（DEC-20261224-phone-remote・DEC-20261226-phone-fewer-taps）：頼むことを書く → 内容を確かめる → 開始。
// 選べるのはプロジェクト・リポジトリ・エージェントまで。名前とブランチは Mac の「新しい作業」と同じ規則で付ける。
import { useState } from "react";
import { tr } from "../shared/i18n";
import { call, errorMessage } from "../shared/api/ipc";
import { useNotifications } from "../shared/notifications/store";
import { Button, ErrorBox, Field, Loading } from "../shared/ui";
import { useQuery } from "../shared/api/useQuery";
import { autoBranchName, defaultProjectId, titleFromObjective } from "../features/projects/newWorkDraft";
import { useArmed } from "./armed";
import { goBack, replaceRoute } from "./nav";

interface PhoneProject {
  id: string;
  displayName: string;
  liveRuns: number;
  defaultProfileId: string | null;
  repos: { repo: string; exists: boolean }[];
  homeUnit: { slug: string; branchSummary: string | null; exists: boolean } | null;
}
interface Shown {
  id: string;
  title: string;
  branch: string | null;
  projectName: string;
  place: string;
  newFolder: boolean;
  agent: { name: string; icon: string | null } | null;
  warnings: string[];
  /** スマホからは始めない理由 */
  blocked: string[];
}

/** 書きかけ（一覧へ戻っても消さない。画面を閉じるまで） */
let draft = { objective: "", projectId: "", agent: "" };

export function NewWorkScreen() {
  const toast = useNotifications((s) => s.toast);
  const projects = useQuery(["projects", "units"], () => call<PhoneProject[]>("project_list"), []);
  const agents = useQuery(["profiles"], () => call<{ id: string; name: string; icon: string | null }[]>("profile_list"), []);
  const [f, setF] = useState(draft);
  const set = (p: Partial<typeof draft>) => {
    draft = { ...draft, ...p };
    setF(draft);
  };
  const [chosen, setChosen] = useState<string[]>([]);
  const [shown, setShown] = useState<Shown | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  /** タスクは作ったが、起動の前に止めた理由（Mac で確かめてもらう） */
  const [held, setHeld] = useState<{ title: string; reasons: string[] } | null>(null);

  const list = projects.data ?? [];
  const project = list.find((p) => p.id === f.projectId) ?? list.find((p) => p.id === defaultProjectId(list));
  const home = project?.homeUnit?.exists ? project.homeUnit : null;
  const repos = project ? (project.repos.length === 1 ? [project.repos[0].repo] : project.repos.map((r) => r.repo).filter((r) => chosen.includes(r))) : [];
  const title = titleFromObjective(f.objective);
  const writing = !!project && !shown && !held;
  const armed = useArmed(!!shown);
  /** 「プロジェクトの既定」が何になるか */
  const usual = agents.data?.find((a) => a.id === project?.defaultProfileId)?.name;
  const ready = !!project && title !== "" && (!!home || repos.length > 0);

  const preview = async () => {
    if (!project) return;
    setFailed(null);
    try {
      const base = { projectId: project.id, title, objective: f.objective.trim(), agent: f.agent || null };
      if (home) setShown(await call<Shown>("work_preview", { ...base, home: true }));
      else {
        const b = await call<{ local: string[]; remote: string[] }>("project_repo_branches", { projectId: project.id, repo: repos[0] });
        setShown(await call<Shown>("work_preview", { ...base, repos, branch: autoBranchName(title, new Set([...b.local, ...b.remote])) }));
      }
    } catch (e) {
      setFailed(errorMessage(e));
    }
  };

  const start = async () => {
    if (!shown) return;
    try {
      const r = await call<{ runId: string | null; launched: boolean; launchBlockers: string[]; warnings: string[] }>("work_start", { previewId: shown.id });
      set({ objective: "" });
      for (const w of r.warnings) toast("info", w);
      if (r.launched && r.runId) replaceRoute({ screen: "run", runId: r.runId });
      else {
        setHeld({ title: shown.title, reasons: r.launchBlockers });
        setShown(null);
      }
    } catch (e) {
      // 見せた内容は1回だけ使える。もう一度、内容を確かめるところから
      setShown(null);
      setFailed(errorMessage(e));
    }
  };

  return (
    <>
      <header className="mb-head">
        <button type="button" className="mb-back" onClick={goBack} aria-label={tr("一覧へ戻る", "Back to the list")}>
          ←
        </button>
        <h1 className="grow">{tr("新しい作業", "New work")}</h1>
      </header>
      <main className={`mb-body${writing ? " mb-form" : ""}`}>
        <ErrorBox error={projects.error ?? agents.error} onRetry={projects.reload} />
        {projects.loading && !projects.data && <Loading />}
        {projects.data?.length === 0 && <p className="dim">{tr("プロジェクトがありません。Mac で作ってください", "No projects. Create one on your Mac")}</p>}
        {failed && (
          <p className="mb-err" role="alert">
            {failed}
          </p>
        )}
        {held && (
          <div className="notice notice-amber" role="alert">
            <b>{tr(`「${held.title}」のタスクは作りましたが、起動していません。Mac で確かめて始めてください`, `Created the task “${held.title}” but didn't start it. Check it on your Mac, then start it there`)}</b>
            {held.reasons.map((x) => (
              <div key={x} className="small">
                {x}
              </div>
            ))}
          </div>
        )}
        {project && shown && (
          <>
            <dl className="mb-kv">
              <dt>{tr("タスク", "Task")}</dt>
              <dd>
                <b>{shown.title}</b>
              </dd>
              <dt>{tr("プロジェクト", "Project")}</dt>
              <dd>{shown.projectName}</dd>
              <dt>{tr("場所", "Place")}</dt>
              <dd>
                {shown.place} <span className="dim">{shown.newFolder ? tr("新しい作業フォルダ", "new working folder") : tr("既にある作業フォルダ", "existing working folder")}</span>
              </dd>
              {shown.branch && (
                <>
                  <dt>{tr("ブランチ", "Branch")}</dt>
                  <dd className="mono">{shown.branch}</dd>
                </>
              )}
              <dt>{tr("エージェント", "Agent")}</dt>
              <dd>{shown.agent ? [shown.agent.icon, shown.agent.name].filter(Boolean).join(" ") : tr("なし", "None")}</dd>
              <dt>{tr("頼むこと", "Request")}</dt>
              <dd>{f.objective.trim()}</dd>
            </dl>
            {shown.blocked.length > 0 && (
              <div className="notice notice-amber" role="alert">
                <b>{tr("スマホからは始められません。Mac で確かめてください", "Can't start this from the phone. Check it on your Mac")}</b>
                {shown.blocked.map((b) => (
                  <div key={b} className="small">
                    {b}
                  </div>
                ))}
              </div>
            )}
            {shown.warnings.map((w) => (
              <div key={w} className="notice notice-amber small">
                {w}
              </div>
            ))}
          </>
        )}
        {writing && (
          <>
            <Field label={tr("頼むこと", "Request")}>
              <textarea rows={6} value={f.objective} onChange={(e) => set({ objective: e.target.value })} placeholder={tr("ログインの不具合を直して、テストを追加して", "Fix the login bug and add tests")} />
            </Field>
            <Field label={tr("プロジェクト", "Project")}>
              <select
                value={project.id}
                onChange={(e) => {
                  set({ projectId: e.target.value });
                  setChosen([]);
                }}
              >
                {list.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.displayName}
                  </option>
                ))}
              </select>
            </Field>
            {home ? (
              <p className="dim small">{tr(`場所：${home.slug}（既定の作業フォルダ）`, `Place: ${home.slug} (default working folder)`)}</p>
            ) : (
              project.repos.length > 1 && (
                <Field label={tr("使うリポジトリ", "Repositories")} group>
                  {project.repos.map((r) => (
                    <label key={r.repo} className="mb-repo">
                      <input type="checkbox" checked={chosen.includes(r.repo)} onChange={(e) => setChosen(e.target.checked ? [...chosen, r.repo] : chosen.filter((x) => x !== r.repo))} />
                      {r.repo}
                    </label>
                  ))}
                </Field>
              )
            )}
            {!home && project.repos.length === 0 && <p className="dim">{tr("このプロジェクトにはリポジトリがありません", "This project has no repositories")}</p>}
            <Field label={tr("エージェント", "Agent")}>
              <select value={f.agent} onChange={(e) => set({ agent: e.target.value })}>
                <option value="">{usual ? tr(`プロジェクトの既定（${usual}）`, `Project default (${usual})`) : tr("プロジェクトの既定", "Project default")}</option>
                {(agents.data ?? []).map((a) => (
                  <option key={a.id} value={a.id}>
                    {[a.icon, a.name].filter(Boolean).join(" ")}
                  </option>
                ))}
              </select>
            </Field>
          </>
        )}
      </main>
      {(held || shown || writing) && (
        <footer className="mb-bar">
          {held ? (
            <Button onClick={goBack}>{tr("一覧へ", "Back to the list")}</Button>
          ) : shown ? (
            <>
              <Button onClick={() => setShown(null)}>{tr("直す", "Edit")}</Button>
              {shown.blocked.length === 0 && (
                <Button variant="primary" disabled={!armed} onClick={start} busyLabel={tr("始めています…", "Starting…")}>
                  {tr("開始", "Start")}
                </Button>
              )}
            </>
          ) : (
            <Button variant="primary" disabled={!ready} onClick={preview} busyLabel={tr("確かめています…", "Checking…")}>
              {tr("内容を確かめる", "Review")}
            </Button>
          )}
        </footer>
      )}
    </>
  );
}
