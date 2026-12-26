// 新しい作業（DEC-20261126-new-work）：リポジトリ・ブランチ（既存／新規）・タスク・資料を1画面で指定し、
// 作成時点で作業場所（作業フォルダ：worktree＋config/TASK.md＋config/docs＋CLAUDE.md）とタスクを用意する。
// ブランチは名前を1つ入力するだけ：手元にあれば既存、originにだけあれば取得、なければ分岐元から新規（判定はRust側の計画で行う）。
// 「開始」は確認が必要な場合を除き、そのまま起動する（DEC-20261126-request-as-first-message）。作業場所を後で選ぶ場合はタスクだけを作る。
// AIに作業を作らせるのはアシスタントの変更案（DEC-20261128-assistant-and-proposals）に一本化した（DEC-20261129-ai-entry-and-library）。課題の写しは作業フォルダの config/docs/ に置く。
// DEC-20261128-stress-free-usability・DEC-20261212-unify-new-work：依頼文からタスク名を自動で付ける（名前だけの登録も可）。ブランチは yoke/…、分岐元は既定を使い、
// 1行の要約で見せる（「変更」で欄を開く）。書きかけは閉じても残し、作成したときだけ消す。
import { useEffect, useMemo, useRef, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi, type NewWorkInitial } from "../../app/navigation/store";
import { Branch, Button, ErrorBox, Field, Hint, Icon, Modal, Pill } from "../../shared/ui";
import { workAsk } from "../assistant/context";
import { useAssistant } from "../assistant/store";
import { autoBranchName, defaultProjectId, planProblem, slugFromBranch, titleFromObjective } from "./newWorkDraft";
import { quickLaunchBlockers, quickLaunchRequest } from "./quickLaunch";
import { EMPTY_NEW_WORK, useNewWorkDraft, type NewWorkDoc, type NewWorkFields } from "./newWorkStore";
import { StartFromFolder } from "./ProjectRepos";
import { LaunchSelects, launchText, useLaunchContext } from "./LaunchFields";
import { EMPTY_LAUNCH, launchPatch } from "../tasks/taskLaunch";
import { applyPlaybook } from "../library/playbooks/model";
import { ManagedFields } from "../executions/ManagedFields";
import { startPlan } from "../executions/start";
import { plural, tr } from "../../shared/i18n";

/** 作成に使う値 */
interface Vals {
  projectId: string;
  chosen: string[];
  title: string;
  objective: string;
  branch: string;
  base: string;
  slug: string;
  issues: string[];
  /** 作業フォルダ名を自動で付けている（ぶつかったら連番にしてよい） */
  autoSlug: boolean;
}

function fmtSize(n: number): string {
  if (n < 1024) return `${n}B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)}KB`;
  return `${(n / 1024 / 1024).toFixed(1)}MB`;
}

/** 開いたときの値：前回の書きかけ。課題・変更案から開いたときはその値（書きかけとは別に扱う） */
function initialFields(saved: NewWorkFields | null, projectId: string | null, initial?: NewWorkInitial): NewWorkFields {
  let f: NewWorkFields = saved ?? EMPTY_NEW_WORK;
  // ブランチを指定して開いたときは、その名前で新しい作業フォルダを作る
  if (initial) f = { ...EMPTY_NEW_WORK, chosen: initial.repos, title: initial.title, objective: initial.objective, branch: initial.branch, base: initial.base, showDetails: initial.branch !== "", newFolder: initial.branch !== "" };
  // 以前の書きかけ（追加された欄がないもの）
  if (f.newFolder === undefined) f = { ...f, newFolder: false };
  if (f.deferWorkspace === undefined) f = { ...f, deferWorkspace: false };
  if (!f.launch) f = { ...f, launch: EMPTY_LAUNCH };
  if (f.playbookId === undefined) f = { ...f, playbookId: "" };
  if (f.managed === undefined) f = { ...f, managed: null };
  if (projectId && projectId !== f.projectId) f = { ...f, projectId, chosen: initial ? f.chosen : [] };
  return f;
}

export function NewWork({ projectId: initialProject, initial, onClose }: { projectId: string | null; initial?: NewWorkInitial; onClose: () => void }) {
  const { navigate, toast, requestLaunch } = useUi();
  const store = useNewWorkDraft.getState();
  const [f, setF] = useState<NewWorkFields>(() => initialFields(store.draft, initialProject, initial));
  const set = (patch: Partial<NewWorkFields>) => setF((cur) => ({ ...cur, ...patch }));
  // 書きかけを残す（閉じても消えない。作成したら clear）。
  // 課題・変更案から開いたときは保存しない：先にあった書きかけを上書きして失わせないため
  const created = useRef(false);
  const keepsDraft = !initial;
  useEffect(() => {
    if (keepsDraft && !created.current) useNewWorkDraft.getState().save(f);
  }, [f]); // eslint-disable-line react-hooks/exhaustive-deps

  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  // プレイブック（DEC-20261216-playbooks）。1件もなければ欄を出さない
  const playbooks = useQuery(["playbooks", "profiles"], () => call<any[]>("playbook_list", { filter: {} }), []);
  const playbook = (playbooks.data ?? []).find((b) => b.id === f.playbookId) ?? null;
  const projectId = f.projectId;
  useEffect(() => {
    const list = projects.data ?? [];
    // 入口が選んでいない・書きかけもないときの既定（DEC-20261212-new-work-dialog）
    if (list.length && !list.some((p) => p.id === projectId)) set({ projectId: defaultProjectId(list) ?? "", chosen: [] });
  }, [projects.data, projectId]); // eslint-disable-line react-hooks/exhaustive-deps
  const project = useQuery(["projects"], () => (projectId ? call<any>("project_get", { id: projectId }) : Promise.resolve(null)), [projectId]);
  const repos: any[] = project.data?.repos ?? [];
  // プロジェクトの既定の作業フォルダ（DEC-20261203-read-only-main-clone）。あればそこで作業する（「新しく作る」を選ばない限り）
  const home: any = project.data?.id === projectId ? project.data?.homeUnit ?? null : null;
  const projectLoaded = project.data?.id === projectId;
  const deferWorkspace = f.deferWorkspace || (projectLoaded && repos.length === 0);
  const useHome = !deferWorkspace && !!home && home.exists && !f.newFolder;
  const newFolder = !deferWorkspace && !useHome;
  const hasAttachments = f.docs.length > 0 || (initial?.issues.length ?? 0) > 0;
  // 変更案から開いたとき、プロジェクトの読み込み後に使うリポジトリ
  const pendingChosen = useRef<string[] | null>(initial?.repos.length ? initial.repos : null);
  const loadedId: string | undefined = project.data?.id;
  useEffect(() => {
    if (loadedId !== projectId) return; // 前のプロジェクトの内容で選ばない
    const valid = (rs: string[]) => rs.filter((r) => repos.some((x) => x.repo === r));
    const pick = pendingChosen.current ? valid(pendingChosen.current) : valid(f.chosen).length > 0 ? valid(f.chosen) : repos.length === 1 ? [repos[0].repo] : [];
    pendingChosen.current = null;
    // リポジトリが1つならそれを使う（複数なら選んでもらう）
    if (!(pick.length === f.chosen.length && pick.every((r, i) => r === f.chosen[i]))) set({ chosen: pick });
  }, [projectId, loadedId, repos.length]); // eslint-disable-line react-hooks/exhaustive-deps
  const chosen = f.chosen;

  const [plan, setPlan] = useState<any>(null);
  const [err, setErr] = useState<unknown>(null);
  const firstRepo = chosen[0] ?? null;
  const branches = useQuery([], () => (projectLoaded && newFolder && firstRepo ? call<any>("project_repo_branches", { projectId, repo: firstRepo }) : Promise.resolve(null)), [projectId, firstRepo, projectLoaded, newFolder]);
  const known = useMemo(() => new Set<string>([...(branches.data?.local ?? []), ...(branches.data?.remote ?? [])]), [branches.data]);

  // 入力のない欄は自動の値を使う
  const title = f.title.trim() || titleFromObjective(f.objective);
  const autoBranch = useMemo(() => autoBranchName(title, known), [title, known]);
  const branch = f.branch.trim() || autoBranch;
  const autoSlug = slugFromBranch(branch);
  const theSlug = f.slug.trim() || autoSlug;
  const isExisting = known.has(branch);
  const defaultBase: string | null = branches.data?.defaultBase ?? null;
  const baseLabel = f.base || defaultBase;
  // 入力を変えたら計画は作り直す
  useEffect(() => setPlan(null), [projectId, chosen, branch, f.base, theSlug, f.fetch, title, f.objective, deferWorkspace, useHome]);
  const [working, setWorking] = useState(false);
  const inFlight = useRef(false);

  // タスクの起動の設定（DEC-20261205-task-agent-model-mode）
  const lctx = useLaunchContext(f.launch, project.data?.id === projectId ? project.data : null);
  const needsRepo = newFolder && repos.length > 1 && chosen.length === 0;
  const ready = projectLoaded && !!projectId && title !== "" && (deferWorkspace ? !hasAttachments : useHome || (chosen.length > 0 && branch !== "" && theSlug !== ""));
  const addDocs = async () => {
    try {
      const r = await call<any>("docs_pick_files");
      if (r.cancelled) return;
      setF((cur) => ({ ...cur, docs: [...cur.docs, ...r.docs.filter((d: NewWorkDoc) => !cur.docs.some((c) => c.displayPath === d.displayPath))] }));
      for (const x of r.rejected ?? []) toast("error", `${x.name}: ${x.reason}`);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const current = (): Vals => ({ projectId, chosen, title, objective: f.objective, branch, base: f.base, slug: theSlug, issues: initial?.issues ?? [], autoSlug: !f.slug.trim() });

  /** 作った作業フォルダでそのまま起動する。確認が要る点があればfalse（起動ダイアログを開く） */
  const startNow = async (taskId: string, unitId: string | undefined, v: Vals): Promise<boolean> => {
    try {
      const proj = v.projectId === project.data?.id ? project.data : await call<any>("project_get", { id: v.projectId });
      const p = await call<any>("session_plan_launch", { request: quickLaunchRequest(taskId, unitId, proj, f.launch.profileId, f.managed) });
      const why = quickLaunchBlockers(p, v.objective.trim() !== "");
      if (why.length > 0) {
        toast("info", tr(`起動内容を確認してください：${why[0]}`, `Review the launch details: ${why[0]}`));
        return false;
      }
      const r = await startPlan(p);
      navigate({ screen: "session", id: r.runId });
      return true;
    } catch (e) {
      toast("error", errorMessage(e));
      return false;
    }
  };

  /** 計画して、問題も注意もなければそのまま作る。注意だけなら確認してから作る */
  const run = async (launch: boolean, confirmed = false, v: Vals = current()) => {
    if (inFlight.current || !ready) return;
    inFlight.current = true;
    setWorking(true);
    setErr(null);
    try {
      let unitId: string | undefined;
      let shared: any = null;
      const warnings: string[] = [];
      if (!deferWorkspace) {
        let p = plan;
        if (useHome) {
          // 既定の作業フォルダを使う（作業フォルダは作らない）
          p = { sharedUnit: { id: home.id, slug: home.slug } };
        } else if (!p || !confirmed) {
          p = await call<any>("unit_plan", {
            projectId: v.projectId,
            request: { slug: v.slug, autoSlug: v.autoSlug, allowShare: true, repos: v.chosen.map((repo) => ({ repo })), branch: v.branch.trim(), base: v.base || null, goal: v.objective, focus: v.title.trim(), fetch: f.fetch, issues: v.issues },
          });
          setPlan(p);
          const problem = planProblem(p);
          if (problem) {
            set({ showDetails: true });
            toast("error", tr(`作成できません：${problem}`, `Can't create: ${problem}`));
            return;
          }
          if ((p.warnings ?? []).length > 0 && !confirmed) return;
        }
        // 同じブランチを開いている作業フォルダがあれば共有する（DEC-20261127-second-task-same-branch）。なければ作る
        shared = p.sharedUnit ?? null;
        const unit = shared ?? (await call<any>("unit_create", { planId: p.planId }));
        unitId = unit.id;
        warnings.push(...(shared ? [] : unit.warnings ?? []));
        if (f.docs.length > 0) {
          const r = await call<any>("unit_attach_docs", { unitId, pickIds: f.docs.map((d) => d.pickId) });
          warnings.push(...(r.warnings ?? []));
        }
        if (v.issues.length > 0) {
          // 課題の写し（読めなければ注意だけ）
          try {
            const r = await call<any>("unit_attach_issues", { projectId: v.projectId, unitId, issues: v.issues });
            warnings.push(...(r.warnings ?? []));
          } catch (e) {
            warnings.push(errorMessage(e));
          }
        }
      }
      let task = await call<any>("task_create", { projectId: v.projectId, title: v.title.trim(), objective: v.objective });
      // 起動の設定はタスクに残す（2回目以降の起動でも使う。DEC-20261205-task-agent-model-mode）
      const launchSet = launchPatch(f.launch, lctx.codex);
      // プレイブックはその時点の中身をタスクへ写す（計画の「残り」に段が入る。DEC-20261216-playbooks）
      const patch = { ...(launchSet ? { launch: launchSet } : {}), ...(playbook ? { playbookId: playbook.id } : {}) };
      if (Object.keys(patch).length) task = await call<any>("task_update", { id: task.id, expectedRevision: task.revision, patch });
      // 作成できたので書きかけは消す（以後の状態の変化で残さない）
      created.current = true;
      if (keepsDraft) useNewWorkDraft.getState().clear();
      warnings.forEach((w) => toast("info", w));
      // リポジトリのないプロジェクトの管理実行は、登録したフォルダでそのまま始める（作業フォルダは要らない）
      const inProject = !!f.managed && repos.length === 0;
      const started = launch && (!!unitId || inProject) && !f.reviewLaunch && (await startNow(task.id, unitId, v));
      const where = shared ? tr(`（既存の作業フォルダ「${shared.slug}」）`, ` (existing working folder “${shared.slug}”)`) : "";
      toast("success", started ? tr(`「${v.title.trim()}」を作成して開始しました${where}`, `Created and started “${v.title.trim()}”${where}`) : tr(`「${v.title.trim()}」を作成しました${where}`, `Created “${v.title.trim()}”${where}`));
      onClose();
      if (started) return;
      if (launch) requestLaunch(task.id, unitId, f.managed ? { profileId: f.launch.profileId || null, workspace: null, by: "", managed: f.managed } : undefined);
      navigate({ screen: "task", id: task.id });
    } catch (e) {
      setErr(e);
    } finally {
      inFlight.current = false;
      setWorking(false);
    }
  };
  const activePlan = newFolder ? plan : null;
  const planRepos: any[] = activePlan?.repos ?? [];
  const blocked = !!activePlan && planProblem(activePlan) !== null;
  const needsConfirm = !!activePlan && !blocked && (activePlan.warnings ?? []).length > 0;
  const showDetails = f.showDetails || needsRepo;
  const projectName: string = (projects.data ?? []).find((p) => p.id === projectId)?.displayName ?? "";

  return (
    <Modal
      wide
      title={tr("新しい作業", "New work")}
      onClose={() => { if (!inFlight.current) onClose(); }}
      footer={
        <>
          {blocked ? (
            <span className="small grow ellipsis amber" title={planProblem(activePlan) ?? ""}>
              {planProblem(activePlan)}
            </span>
          ) : (
            <span className="grow">
              <Button
                variant="ghost"
                disabled={working}
                title={tr("書いた内容をアシスタントの入力欄に入れます（送信はあなたが行います）", "Puts what you wrote in the assistant's input (you send it)")}
                onClick={() => {
                  useAssistant.getState().ask(workAsk(f.objective, projectId));
                  onClose();
                }}
              >
                {tr("アシスタント", "Assistant")}
              </Button>
            </span>
          )}
          <Button disabled={!ready || blocked || working} onClick={() => run(false, needsConfirm)} busyLabel={tr("作成中…", "Creating…")} title={deferWorkspace ? tr("タスクだけを作成し、作業場所は開始時に選びます", "Creates only the task; choose where to work when starting") : tr("作るだけで、エージェントは起動しません", "Creates it without starting an agent")}>
            {needsConfirm ? tr("続けて作成", "Create anyway") : tr("作成", "Create")}
          </Button>
          <Button
            variant="primary"
            disabled={!ready || blocked || working}
            onClick={() => run(true, needsConfirm)}
            busyLabel={tr("作成中…", "Creating…")}
            title={deferWorkspace || f.reviewLaunch ? tr("作成して、起動内容を確認します", "Creates it, then lets you review the launch") : tr("作成して、エージェントを起動します", "Creates it and starts the agent")}
          >
            {needsConfirm ? tr("続けて開始", "Start anyway") : tr("開始", "Start")}
          </Button>
        </>
      }
    >
      <fieldset className="newwork-fields" disabled={working}>
      {initial?.by && <div className="notice notice-amber small">{tr(<>入力：{initial.by}</>, <>Filled in by: {initial.by}</>)}</div>}
      {projects.data && projects.data.length === 0 && (
        <div className="notice small row">
          <span className="grow">{tr("プロジェクトなし", "No projects")}</span>
          <StartFromFolder variant="default" />
        </div>
      )}
      {(playbooks.data ?? []).length > 0 && (
        <Field label={tr("プレイブック", "Playbook")} hint={tr("工程が計画の「残り」に入ります。頼むことが空ならひな形を、エージェントが既定ならプレイブックのものを入れます", "Its steps go into the plan's “Next”. Fills the request template if the request is empty, and its agent if the agent is the default")}>
          <select value={playbook ? playbook.id : ""} onChange={(e) => setF((cur) => applyPlaybook({ ...cur, playbookId: e.target.value }, (playbooks.data ?? []).find((b) => b.id === e.target.value) ?? null))}>
            <option value="">{tr("使わない", "None")}</option>
            {(playbooks.data ?? []).map((b) => (
              <option key={b.id} value={b.id} title={b.useWhen}>
                {b.name}
                {b.useWhen ? ` — ${b.useWhen}` : ""}
              </option>
            ))}
          </select>
        </Field>
      )}
      <Field label={tr("頼むこと", "Request")}>
        <textarea
          autoFocus
          rows={6}
          value={f.objective}
          onChange={(e) => set({ objective: e.target.value })}
          placeholder={tr("ログインの不具合を直して、テストを追加して", "Fix the login bug and add tests")}
        />
      </Field>
      <ManagedFields value={f.managed} onChange={(managed) => set({ managed })} />
      <button className="newwork-summary small" onClick={() => set({ showDetails: !f.showDetails })} aria-expanded={showDetails} title={showDetails ? tr("たたむ", "Collapse") : tr("変更", "Change")}>
        <span className="mono">{projectName}</span>
        {useHome && (
          <span className="ellipsis" title={home.displayPath}>
            <span className="dim">{home.slug}</span> {home.branchSummary && <Branch>{home.branchSummary}</Branch>}
          </span>
        )}
        {deferWorkspace && <span className="dim">{tr("作業場所は開始時に選ぶ", "Choose where to work when starting")}</span>}
        {newFolder && chosen.length > 1 && <span className="dim">{tr(<>{chosen.length} リポジトリ</>, <>{plural(chosen.length, "repository", "repositories")}</>)}</span>}
        {newFolder && branch && (
          <span className="ellipsis">
            <Branch>{branch}</Branch>
            {!isExisting && baseLabel && <span className="dim"> ← {baseLabel}</span>}
          </span>
        )}
        <span className="spacer" />
        <Icon name="chevron" size={12} className={showDetails ? "" : "icon-closed"} />
      </button>
      <button className="newwork-summary small" onClick={() => set({ showDetails: !f.showDetails })} aria-expanded={showDetails} title={tr("エージェント・モデル・権限モード（変更）", "Agent, model and permission mode (change)")}>
        <span className="dim">{tr("起動", "Launch")}</span>
        <span className="ellipsis">{launchText(f.launch, lctx)}</span>
        <span className="spacer" />
      </button>
      {needsRepo && <div className="notice notice-amber small">{tr("リポジトリ未選択", "No repository selected")}</div>}
      {showDetails && (
        <div className="newwork">
          <div className="newwork-main">
            <Field label={tr("タスク名", "Task name")} hint={tr("空なら頼むことの1行目", "Uses the first line of the request if empty")}>
              <input value={f.title} onChange={(e) => set({ title: e.target.value })} placeholder={titleFromObjective(f.objective) || tr("ログインの不具合を直す", "Fix the login bug")} />
            </Field>
            <div className="field">
              <span className="field-label">{tr("資料", "Documents")}</span>
              {f.docs.length > 0 && (
                <ul className="newwork-docs">
                  {f.docs.map((d) => (
                    <li key={d.pickId} title={d.displayPath}>
                      <span className="ellipsis grow">{d.name}</span>
                      <span className="dim small">{fmtSize(d.size)}</span>
                      <button className="iconbtn" aria-label={tr(`${d.name} を外す`, `Remove ${d.name}`)} onClick={() => set({ docs: f.docs.filter((x) => x.pickId !== d.pickId) })}>
                        <span className="icon" aria-hidden="true">
                          ×
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              <div>
                <Button size="sm" disabled={deferWorkspace} onClick={addDocs} title={deferWorkspace ? tr("資料を追加するには作業フォルダを選んでください", "Choose a working folder to add documents") : tr("作業フォルダの config/docs/ にコピーします（原本は変更しません）", "Copied to config/docs/ in the working folder (originals are unchanged)")}>
                  {tr("追加", "Add")}
                </Button>
              </div>
            </div>
            <LaunchSelects value={f.launch} onChange={(launch) => set({ launch })} ctx={lctx} />
          </div>
          <div className="newwork-side">
            <Field label={tr("プロジェクト", "Project")}>
              <select value={projectId} onChange={(e) => set({ projectId: e.target.value, chosen: [] })}>
                {(projects.data ?? []).map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.displayName}
                  </option>
                ))}
              </select>
            </Field>
            <Field label={tr("作業場所", "Where to work")}>
              <select value={deferWorkspace ? "later" : useHome ? "home" : "new"} onChange={(e) => set({ deferWorkspace: e.target.value === "later", newFolder: e.target.value === "new" })}>
                <option value="later" disabled={hasAttachments}>{tr("開始時に選ぶ（タスクだけ作成）", "Choose when starting (create only the task)")}</option>
                {home && home.exists && <option value="home">{tr(`${home.slug}（既定）`, `${home.slug} (default)`)}</option>}
                {repos.length > 0 && <option value="new">{tr("＋ 新しく作る", "+ Create a new one")}</option>}
              </select>
            </Field>
            {newFolder && repos.length > 1 && (
              <div className="field">
                <span className="field-label">{tr("リポジトリ", "Repository")}</span>
                <div className="newwork-repos">
                  {repos.map((r) => (
                    <label key={r.repo} className="pick-repo small">
                      <input type="checkbox" checked={chosen.includes(r.repo)} onChange={(e) => set({ chosen: e.target.checked ? [...chosen, r.repo] : chosen.filter((x) => x !== r.repo) })} />
                      <span className="mono ellipsis">{r.repo}</span>
                    </label>
                  ))}
                </div>
              </div>
            )}
            {newFolder && (
            <Field label={tr("ブランチ", "Branch")} hint={tr("空なら自動で作ります", "Created automatically if empty")} note={isExisting ? <Pill tone="info">{tr("既存", "Existing")}</Pill> : undefined}>
              <input list="newwork-branches" value={f.branch} onChange={(e) => set({ branch: e.target.value })} placeholder={autoBranch} spellCheck={false} />
              <datalist id="newwork-branches">
                {[...known].slice(0, 200).map((b) => (
                  <option key={b} value={b} />
                ))}
              </datalist>
            </Field>
            )}
            {newFolder && !isExisting && (
              <Field label={tr("分岐元", "Branch from")} note={!f.base && !defaultBase && branches.data ? <span className="amber">{tr("分岐元を選んでください", "Choose where to branch from")}</span> : undefined}>
                <select value={f.base} onChange={(e) => set({ base: e.target.value })}>
                  <option value="">{defaultBase ?? "—"}</option>
                  {[...known].slice(0, 200).map((b) => (
                    <option key={b} value={b}>
                      {b}
                    </option>
                  ))}
                </select>
              </Field>
            )}
            <details className="advanced">
              <summary>{tr("詳細", "Details")}</summary>
              {newFolder && (
                <>
                  <Field label={tr("作業フォルダ名", "Working folder name")}>
                    <input value={f.slug} placeholder={autoSlug} spellCheck={false} onChange={(e) => set({ slug: e.target.value })} />
                  </Field>
                  <label className="toggle small">
                    <input type="checkbox" checked={f.fetch} onChange={(e) => set({ fetch: e.target.checked })} /> {tr("origin から取得", "Fetch from origin")}
                  </label>
                </>
              )}
              <label className="toggle small">
                <input type="checkbox" checked={f.reviewLaunch} onChange={(e) => set({ reviewLaunch: e.target.checked })} /> {tr("起動内容を確認", "Review launch details")}
              </label>
            </details>
          </div>
        </div>
      )}
      <ErrorBox error={err ?? project.error ?? projects.error} />
      {activePlan && (
        <div className="newwork-plan">
          {activePlan.sharedUnit && (
            <div className="notice small">
              <Hint text={tr("同じブランチを開いている作業フォルダを使います", "Uses the working folder that already has this branch open")}>{tr("共有", "Shared")}</Hint> <span className="mono">{activePlan.sharedUnit.displayPath}</span>
            </div>
          )}
          {activePlan.slugChanged && <div className="notice small"><span className="mono">{theSlug} → {activePlan.slug}</span></div>}
          {(activePlan.problems ?? []).map((p: string) => (
            <div key={p} className="notice notice-amber small">
              {p}
            </div>
          ))}
          {planRepos.map((r) => (
            <div key={r.repo} className={`newwork-plan-row small ${r.problem ? "is-problem" : ""}`}>
              <span className="mono">{r.folder}</span>
              <span className="grow">{r.problem ?? r.modeLabel}</span>
            </div>
          ))}
          {(activePlan.warnings ?? []).map((w: string) => (
            <div key={w} className="notice small">
              {w}
            </div>
          ))}
        </div>
      )}
      </fieldset>
    </Modal>
  );
}
