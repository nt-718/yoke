// プロジェクト＝名前＋リポジトリのリスト＋基準フォルダ（任意、DEC-20261126-project-repository-list）。本線のクローンを参照し、作業は作業フォルダで行う（DEC-20261203-read-only-main-clone）。
// 作成ダイアログと、プロジェクト設定のリポジトリ・基準フォルダの管理。フォルダはネイティブのダイアログで選ぶ（パスは渡さない）。
import { useEffect, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { useQuery } from "../../shared/api/useQuery";
import { Branch, Button, Card, ErrorBox, Field, Hint, Icon, KV, Loading, Modal, Pill, Toggle } from "../../shared/ui";
import { autoBasePick, buildProjectRequest, chosenCount, emptyProjectDraft, slugFromName, toggleChosen, type FolderPick, type ProjectDraft, type SourceRoot } from "./projectDraft";
import { chosenByRoot, pickIdOfRoot, restoreProjectDraft, rootOfPickId, useDialogDrafts } from "./dialogDrafts";
import { defaultBranch, normalizeSlug } from "./unitDraft";
import { UnitPlanView } from "./UnitPanel";
import { plural, tr } from "../../shared/i18n";

async function pickFolder(title?: string): Promise<FolderPick | null> {
  const r = await call<any>("project_pick_folder", { title: title ?? null });
  return r?.cancelled ? null : (r as FolderPick);
}

/** 選んだフォルダの候補リポジトリ（チェックボックス）。 */
function PickedRepos({ pick, chosen, onToggle, existing }: { pick: FolderPick; chosen: string[]; onToggle: (repo: string, on: boolean) => void; existing?: Set<string> }) {
  if (pick.repos.length === 0) return <div className="dim small">{tr("リポジトリなし", "No repositories")}</div>;
  return (
    <div className="pick-repos">
      {pick.repos.map((r) => {
        const already = existing?.has(r.repo);
        return (
          <label key={r.repo} className="pick-repo small" title={r.displayPath}>
            <input type="checkbox" checked={chosen.includes(r.repo)} disabled={already} onChange={(e) => onToggle(r.repo, e.target.checked)} />
            <span className="mono ellipsis">{r.repo}</span>
            {r.branch && (
              <span className="dim ellipsis">
                <Branch>{r.branch}</Branch>
              </span>
            )}
            {already && <Pill>{tr("追加済み", "Added")}</Pill>}
          </label>
        );
      })}
    </div>
  );
}

/**
 * 「フォルダを選んで始める」（DEC-20261128-stress-free-usability）：プロジェクトがないときの入口。DEC-20261203-read-only-main-clone からは作成ダイアログ
 * （本線の置き場からリポジトリを選び、作業フォルダも作る）を開き、作ったら「新しい作業」を開く。
 */
export function StartFromFolder({ label = tr("プロジェクトを作成", "Create project"), variant = "primary" }: { label?: string; variant?: "primary" | "default" }) {
  const openNewWork = useUi((s) => s.openNewWork);
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button variant={variant === "primary" ? "primary" : undefined} icon="plus" onClick={() => setOpen(true)}>
        {label}
      </Button>
      {open && <CreateProject onClose={() => setOpen(false)} onCreated={(p) => openNewWork(p.id)} />}
    </>
  );
}

/**
 * 新しいプロジェクト（DEC-20261203-read-only-main-clone）：本線の置き場（設定 sourceRoots）のリポジトリから選び、
 * プロジェクト名の作業フォルダ（git worktree）も一緒に作る。本線のクローンのブランチは変えない。
 */
export function CreateProject({ onClose, onCreated }: { onClose: () => void; onCreated: (p: any) => void }) {
  const toast = useUi((s) => s.toast);
  const sources = useQuery([], () => call<{ roots: SourceRoot[] }>("project_sources"), []);
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  const [roots, setRoots] = useState<SourceRoot[] | null>(null);
  // 閉じても書きかけを残し、次に開いたときに戻す（DEC-20261206-keep-dialog-drafts）。選択は置き場を読み直してから重ねる
  const [kept] = useState(() => useDialogDrafts.getState().project);
  const [d, setD] = useState<ProjectDraft>(() => ({ ...emptyProjectDraft(), name: kept?.name ?? "", nameTouched: kept?.nameTouched ?? false }));
  const [withUnit, setWithUnit] = useState(kept?.withUnit ?? true);
  const [slug, setSlug] = useState(kept?.slug ?? "");
  const [branch, setBranch] = useState(kept?.branch ?? "");
  const [base, setBase] = useState(kept?.base ?? "");
  const [fetch, setFetch] = useState(kept?.fetch ?? true);
  /** undefined＝自動 */
  const [basePick, setBasePick] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    if (sources.data && roots === null) {
      const rs = sources.data.roots;
      setRoots(rs);
      setD((cur) => ({ ...restoreProjectDraft(rs, kept), name: cur.name, nameTouched: cur.nameTouched }));
      if (kept) setBasePick(pickIdOfRoot(kept.baseRoot, rs));
    }
  }, [sources.data, roots, kept]);
  useEffect(() => {
    // 置き場を読む前は選択が空なので、覚えている選択を上書きしない
    if (roots === null) return;
    useDialogDrafts.getState().saveProject({ name: d.name, nameTouched: d.nameTouched, chosenByRoot: chosenByRoot(d, roots), withUnit, slug, branch, base, fetch, baseRoot: rootOfPickId(basePick, roots) });
  }, [d, roots, withUnit, slug, branch, base, fetch, basePick]);
  const [plan, setPlan] = useState<any>(null);
  const [err, setErr] = useState<unknown>(null);
  const allRoots = roots ?? [];
  const theSlug = slug.trim() || slugFromName(d.name);
  const theBase = basePick === undefined ? autoBasePick(d, allRoots) : basePick;
  const edit = (next: ProjectDraft) => {
    setD(next);
    setPlan(null);
  };
  useEffect(() => setPlan(null), [withUnit, theSlug, branch, base, fetch, theBase]);
  const chosen = chosenCount(d);
  const ready = d.name.trim() !== "" && chosen > 0 && (!withUnit || theSlug !== "");
  const request = () => ({ ...buildProjectRequest({ ...d, basePickId: theBase }) });
  const unitRequest = () => ({ slug: theSlug, branch: branch.trim() || null, base: base.trim() || null, fetch });
  const unitsRoot = (settings.data?.workspaceUnitsRoot || "").trim() || "~/dev/worktrees";

  const addRoot = async () => {
    try {
      const p = await pickFolder(tr("本線のクローンの置き場（例: ~/dev/main）か、リポジトリを選択", "Choose where your main clones live (e.g. ~/dev/main) or a repository"));
      if (!p) return;
      const saved: string[] = settings.data?.sourceRoots ?? [];
      if (!saved.includes(p.displayPath)) await call("settings_update", { patch: { sourceRoots: [...saved, p.displayPath] } });
      settings.reload();
      setRoots((cur) => [...(cur ?? []), { ...p, root: p.displayPath, baseCandidate: !p.isRepo, hasClaude: false }]);
      setD((cur) => (cur.picks.some((x) => x.pickId === p.pickId) ? cur : { ...cur, picks: [...cur.picks, p], chosen: { ...cur.chosen, [p.pickId]: p.isRepo ? p.repos.map((r) => r.repo) : [] } }));
      setPlan(null);
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };

  const check = async () => {
    setErr(null);
    try {
      const r = request();
      setPlan(await call<any>("project_plan", { name: r.name, picks: r.picks, basePickId: r.basePickId, request: unitRequest() }));
    } catch (e) {
      setErr(e);
    }
  };
  const create = async () => {
    setErr(null);
    try {
      let created: any;
      if (withUnit) {
        const u = await call<any>("unit_create", { planId: plan.planId });
        for (const w of u.warnings ?? []) toast("info", w);
        created = { id: u.projectId };
        toast("success", tr(`「${d.name.trim()}」と作業フォルダ「${u.slug}」を作成しました`, `Created “${d.name.trim()}” and working folder “${u.slug}”`));
      } else {
        const r = request();
        created = await call<any>("project_create", { name: r.name, picks: r.picks, basePickId: r.basePickId });
        toast("success", tr(`「${created.displayName}」を作成しました`, `Created “${created.displayName}”`));
      }
      useDialogDrafts.getState().clearProject();
      onCreated(created);
      onClose();
    } catch (e) {
      setErr(e);
      setPlan(null);
    }
  };
  const baseOptions = d.picks.filter((p) => allRoots.find((r) => r.pickId === p.pickId)?.baseCandidate);
  const needsPlan = withUnit && !plan?.ok;

  return (
    <Modal
      wide
      title={tr("新しいプロジェクト", "New project")}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          {needsPlan ? (
            <Button variant="primary" disabled={!ready} onClick={check} busyLabel={fetch ? tr("取得中…", "Fetching…") : tr("確認中…", "Checking…")}>
              {tr("確認", "Review")}
            </Button>
          ) : (
            <Button variant="primary" disabled={!ready} onClick={create} busyLabel={withUnit ? tr("作成中…（数分かかることがあります）", "Creating… (may take a few minutes)") : tr("作成中…", "Creating…")}>
              {tr("作成", "Create")}
            </Button>
          )}
        </>
      }
    >
      <ErrorBox error={err ?? sources.error} />
      <Field label={tr("名前", "Name")}>
        <input
          autoFocus
          value={d.name}
          placeholder={tr("分析チャートAI", "Analytics chart AI")}
          onChange={(e) => {
            setD({ ...d, name: e.target.value, nameTouched: true });
            setPlan(null);
          }}
        />
      </Field>
      <h3 style={{ margin: "6px 0" }}>
        <Hint text={tr("本線のクローン（clone してきたリポジトリ）は参照だけにし、変更は作業フォルダで行います。置き場は設定の「作業フォルダ」でも変えられます", "Main clones (the repositories you cloned) are only referenced; changes happen in working folders. You can also change these locations in Settings › Working folder")}>{tr("リポジトリ", "Repositories")}</Hint>
      </h3>
      {!roots && !sources.error && <Loading />}
      {roots && d.picks.length === 0 && (
        <div className="notice small">
          {tr("本線の置き場が未設定です。clone してきたリポジトリを置いているフォルダ（例: ~/dev/main）を追加してください", "No main clone locations yet. Add the folder where you keep your cloned repositories (e.g. ~/dev/main)")}
        </div>
      )}
      {allRoots
        .filter((r) => r.problem)
        .map((r) => (
          <div key={r.root} className="small amber">
            {r.root}: {r.problem}
          </div>
        ))}
      {d.picks.map((p) => (
        <div key={p.pickId} className="pick-group">
          <div className="row small">
            <Icon name="folder" size={13} />
            <span className="mono ellipsis grow">{p.displayPath}</span>
          </div>
          <PickedRepos pick={p} chosen={d.chosen[p.pickId] ?? []} onToggle={(repo, on) => edit(toggleChosen(d, p.pickId, repo, on))} />
        </div>
      ))}
      <div className="row" style={{ margin: "6px 0 10px" }}>
        <Button size="sm" icon="folder" title={tr("設定の本線の置き場にも追加します", "Also adds it to the main clone locations in Settings")} onClick={addRoot}>
          {tr("置き場を追加", "Add location")}
        </Button>
        {baseOptions.length > 0 && (
          <label className="small row" title={tr("CLAUDE.md・.claude/ の置き場。作業フォルダに .claude/ をコピーし、「本線のクローンでそのまま」起動するときのフォルダになります", "Where CLAUDE.md and .claude/ live. .claude/ is copied into working folders, and sessions started without one run here")}>
            {tr("基準フォルダ", "Base folder")}
            <select value={theBase ?? ""} onChange={(e) => setBasePick(e.target.value || null)}>
              <option value="">{tr("なし", "None")}</option>
              {baseOptions.map((p) => (
                <option key={p.pickId} value={p.pickId}>
                  {p.displayPath}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      <Toggle checked={withUnit} onChange={setWithUnit} label={tr("作業フォルダを作る", "Create a working folder")} hint={tr("選んだリポジトリの作業フォルダ（git worktree）をまとめて作り、このプロジェクトの作業場所にします。本線のクローンのブランチは変えません", "Creates working folders (git worktrees) for the chosen repositories and makes them this project's working place. Main clones keep their branches")} />
      {withUnit && (
        <div className="grid grid-2" style={{ marginTop: 6 }}>
          <Field label={tr("作業フォルダ名", "Working folder name")} hint={tr("英小文字・数字・- _ .", "Lowercase letters, digits, - _ .")} note={<span className="mono">{unitsRoot}/{theSlug || "…"}</span>}>
            <input value={slug} placeholder={slugFromName(d.name) || tr("英数字で入力", "Use letters and digits")} onChange={(e) => setSlug(normalizeSlug(e.target.value))} />
          </Field>
          <Field label={tr("ブランチ", "Branch")} hint={tr("手元・origin にあれば開き、なければ分岐元から作ります", "Opens it if it exists locally or on origin, otherwise creates it from the starting point")}>
            <input value={branch} placeholder={defaultBranch(theSlug)} onChange={(e) => setBranch(e.target.value)} />
          </Field>
          <Field label={tr("分岐元", "Branch from")}>
            <input value={base} placeholder={tr("既定のブランチ（origin/main など）", "Default branch (origin/main etc.)")} onChange={(e) => setBase(e.target.value)} />
          </Field>
          <div style={{ alignSelf: "end" }}>
            <Toggle checked={fetch} onChange={setFetch} label={tr("origin から取得", "Fetch from origin")} />
          </div>
        </div>
      )}
      {withUnit && plan && <UnitPlanView plan={plan} />}
    </Modal>
  );
}

/** プロジェクト設定：リポジトリの追加・外す、基準フォルダ、基準フォルダにある未追加のリポジトリ。 */
export function ProjectRepoSettings({ proj, onChanged }: { proj: any; onChanged: () => void }) {
  const toast = useUi((s) => s.toast);
  const [adding, setAdding] = useState<FolderPick | null>(null);
  const [chosen, setChosen] = useState<string[]>([]);
  const repos: any[] = proj.repos ?? [];
  const unadded: any[] = proj.unaddedRepos ?? [];
  const run = async (f: () => Promise<any>, ok: (r: any) => string) => {
    try {
      const r = await f();
      toast("success", ok(r));
      onChanged();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const existingLabels = new Set(repos.map((r) => r.repo));
  return (
    <Card title={tr("リポジトリ", "Repositories")}>
      <KV
        items={[
          [
            <span title={tr("CLAUDE.md・.claude/ の置き場。作業フォルダに .claude/ をコピーし、「そのまま起動」の作業フォルダになります", "Where CLAUDE.md and .claude/ live. .claude/ is copied into working folders, and sessions started without one run here")}>{tr("基準フォルダ", "Base folder")}</span>,
            proj.displayPath ? <span className="mono">{proj.displayPath}</span> : <span className="dim">{tr("なし", "None")}</span>,
          ],
        ]}
      />
      <div className="row" style={{ margin: "6px 0 12px" }}>
        <Button
          size="sm"
          icon="folder"
          onClick={async () => {
            const p = await pickFolder(tr("基準フォルダを選択", "Choose the base folder")).catch((e) => (toast("error", errorMessage(e)), null));
            if (p) await run(() => call("project_set_base", { id: proj.id, pickId: p.pickId }), () => tr("基準フォルダを変更しました", "Changed the base folder"));
          }}
        >
          {tr("変更", "Change")}
        </Button>
        {proj.displayPath && (
          <Button size="sm" onClick={() => run(() => call("project_set_base", { id: proj.id, pickId: null }), () => tr("基準フォルダを外しました", "Removed the base folder"))}>
            {tr("外す", "Remove")}
          </Button>
        )}
      </div>
      <table className="tbl">
        <thead>
          <tr>
            <th>{tr("リポジトリ", "Repository")}</th>
            <th>{tr("場所", "Location")}</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {repos.map((r) => (
            <tr key={r.repo}>
              <td className="mono">
                {r.repo} {!r.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
              </td>
              <td className="mono dim ellipsis" style={{ maxWidth: 320 }} title={r.displayPath}>
                {r.displayPath}
              </td>
              <td>
                <Button size="sm" onClick={() => run(() => call("project_remove_repo", { id: proj.id, repo: r.repo }), () => tr(`「${r.repo}」を外しました（ファイルは変更していません）`, `Removed “${r.repo}” (files are unchanged)`))}>
                  {tr("外す", "Remove")}
                </Button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {repos.length === 0 && <div className="dim small">{tr("リポジトリなし", "No repositories")}</div>}
      {unadded.length > 0 && (
        <div className="notice small" style={{ marginTop: 8 }}>
          <span className="dim">{tr("未追加", "Not added")}</span>
          <div className="row row-wrap" style={{ marginTop: 6 }}>
            {unadded.map((u) => (
              <Button key={u.repo} size="sm" icon="plus" onClick={() => run(() => call("project_add_detected", { id: proj.id, repos: [u.repo] }), () => tr(`「${u.repo}」を追加しました`, `Added “${u.repo}”`))}>
                {u.repo}
              </Button>
            ))}
          </div>
        </div>
      )}
      <div className="row" style={{ marginTop: 8 }}>
        <Button
          size="sm"
          icon="plus"
          onClick={async () => {
            const p = await pickFolder().catch((e) => (toast("error", errorMessage(e)), null));
            if (p) {
              setAdding(p);
              setChosen(p.repos.map((r) => r.repo).filter((r) => !existingLabels.has(r)));
            }
          }}
        >
          {tr("追加", "Add")}
        </Button>
      </div>
      {adding && (
        <Modal
          title={tr("リポジトリを追加", "Add repositories")}
          onClose={() => setAdding(null)}
          footer={
            <>
              <Button onClick={() => setAdding(null)}>{tr("キャンセル", "Cancel")}</Button>
              <Button
                variant="primary"
                disabled={chosen.length === 0}
                onClick={async () => {
                  await run(
                    () => call("project_add_repos", { id: proj.id, pickId: adding.pickId, repos: chosen }),
                    (r) => tr(`${r.changed?.added?.length ?? 0}件追加しました${r.changed?.skipped?.length ? `（入っていたもの ${r.changed.skipped.length}件は追加していません）` : ""}`, `Added ${plural(r.changed?.added?.length ?? 0, "repository", "repositories")}${r.changed?.skipped?.length ? ` (${r.changed.skipped.length} already included)` : ""}`),
                  );
                  setAdding(null);
                }}
              >
                {tr("追加", "Add")}
              </Button>
            </>
          }
        >
          <div className="mono small" style={{ marginBottom: 6 }}>
            {adding.displayPath}
          </div>
          <PickedRepos pick={adding} chosen={chosen} existing={existingLabels} onToggle={(repo, on) => setChosen((cur) => (on ? [...cur, repo] : cur.filter((x) => x !== repo)))} />
        </Modal>
      )}
    </Card>
  );
}
