// テーマ（複数リポジトリの作業単位、DEC-20261126-themes）：作成（リポジトリとブランチを選ぶ→作成内容を確認→作成）・一覧・読み込み・片付け。
// 構成は secretary theme と同じ（<作成先>/<名前>/ に各リポジトリのworktree・config/TASK.md・CLAUDE.md・.code-workspace）。
import { useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { Branch, Button, Card, Empty, ErrorBox, Field, Hint, KV, Loading, Modal, Pill, Toggle } from "../../shared/ui";
import { fmtRelative } from "../../shared/format";
import { OpenInMenu } from "../workspace/PaneTools";
import { ViewOpenMenu } from "../workspace/ViewOpenMenu";
import { branchCandidates, buildUnitRequest, defaultBranch, emptyUnitDraft, normalizeSlug, setRepoChoice, toggleRepo, type UnitDraft } from "./unitDraft";
import { tr } from "../../shared/i18n";

const MODE_TONE: Record<string, string> = { existing: "teal", remote: "teal", new: "muted", detached: "amber" };

export function CreateUnit({ projectId, defaultGoal, defaultSlug, homeDefault, onClose, onCreated }: { projectId: string; defaultGoal?: string; defaultSlug?: string; /** 「このプロジェクトの既定にする」の初期値（既定がないプロジェクトで true。DEC-20261203-read-only-main-clone） */ homeDefault?: boolean; onClose: () => void; onCreated: (unit: any) => void }) {
  const toast = useUi((s) => s.toast);
  const repos = useQuery([], () => call<any[]>("project_repos", { projectId }), [projectId]);
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  const [d, setD] = useState<UnitDraft>(() => ({ ...emptyUnitDraft(defaultGoal ?? ""), slug: defaultSlug ?? "" }));
  const [makeHome, setMakeHome] = useState(!!homeDefault);
  const [branches, setBranches] = useState<Record<string, any>>({});
  const [plan, setPlan] = useState<any>(null);
  const [err, setErr] = useState<unknown>(null);
  const edit = (next: UnitDraft) => {
    setD(next);
    setPlan(null);
  };
  const loadBranches = (repo: string) => {
    if (branches[repo]) return;
    call<any>("project_repo_branches", { projectId, repo })
      .then((b) => setBranches((cur) => ({ ...cur, [repo]: b })))
      .catch(() => {});
  };
  const root = (settings.data?.workspaceUnitsRoot || "").trim() || "~/dev/worktrees";
  const chosen = d.order.filter((r) => d.repos[r]);
  const doPlan = async () => {
    setErr(null);
    try {
      setPlan(await call("unit_plan", { projectId, request: { ...buildUnitRequest(d), makeHome } }));
    } catch (e) {
      setErr(e);
    }
  };
  const create = async () => {
    try {
      const u = await call<any>("unit_create", { planId: plan.planId });
      for (const w of u.warnings ?? []) toast("info", w);
      toast("success", tr(`作業フォルダ「${u.slug}」を作成しました`, `Created working folder “${u.slug}”`));
      onCreated(u);
      onClose();
    } catch (e) {
      setErr(e);
      setPlan(null);
    }
  };
  return (
    <Modal
      wide
      title={tr("新しい作業フォルダ", "New working folder")}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          {!plan?.ok ? (
            <Button variant="primary" onClick={doPlan} disabled={!d.slug.trim() || chosen.length === 0} busyLabel={d.fetch ? tr("取得中…", "Fetching…") : tr("確認中…", "Checking…")}>
              {tr("確認", "Review")}
            </Button>
          ) : (
            <Button variant="primary" onClick={create} busyLabel={tr("作成中…（数分かかることがあります）", "Creating… (may take a few minutes)")}>
              {tr("作成", "Create")}
            </Button>
          )}
        </>
      }
    >
      <ErrorBox error={err} />
      <div className="grid grid-2">
        <div>
          <Field label={tr("名前", "Name")} hint={tr("英小文字・数字・- _ .", "Lowercase letters, digits, - _ .")} note={<span className="mono">{root}/{d.slug || "…"}</span>}>
            <input autoFocus value={d.slug} placeholder="cc-21904-review" onChange={(e) => edit({ ...d, slug: normalizeSlug(e.target.value) })} />
          </Field>
          <Field label={tr("ブランチ", "Branch")} hint={tr("手元・origin にあれば開き、なければ新しく作ります。本線のクローンのブランチは切り替えません", "Opens it if it exists locally or on origin, otherwise creates it. The main clone's branch isn't switched")}>
            <input value={d.branch} placeholder={defaultBranch(d.slug)} onChange={(e) => edit({ ...d, branch: e.target.value })} />
          </Field>
          <Field label={tr("分岐元", "Branch from")}>
            <input value={d.base} placeholder="origin/main" onChange={(e) => edit({ ...d, base: e.target.value })} />
          </Field>
          <Toggle checked={d.fetch} onChange={(v) => edit({ ...d, fetch: v })} label={tr("origin から取得", "Fetch from origin")} />
          <Toggle
            checked={makeHome}
            onChange={(v) => {
              setMakeHome(v);
              setPlan(null);
            }}
            label={tr("このプロジェクトの既定にする", "Make it this project's default")}
            hint={tr("起動・新しい作業・外部アプリで開くときに、この作業フォルダを使います", "Used when starting sessions, new work, and opening in other apps")}
          />
        </div>
        <div>
          <Field label={tr("目的", "Goal")}>
            <textarea rows={3} value={d.goal} onChange={(e) => edit({ ...d, goal: e.target.value })} />
          </Field>
          <Field label={tr("今やること", "Current focus")} hint={tr("空ならエージェントが最初に確認します", "If empty, the agent asks first")}>
            <input value={d.focus} onChange={(e) => edit({ ...d, focus: e.target.value })} placeholder={tr("E2Eテストをレビューする", "Review the E2E tests")} />
          </Field>
          <Field label={tr("課題キー", "Issue keys")} hint={tr("カンマ区切り", "Comma-separated")}>
            <input value={d.issues} onChange={(e) => edit({ ...d, issues: e.target.value })} placeholder="CC-21904" />
          </Field>
        </div>
      </div>
      <h3 style={{ margin: "6px 0" }}>{tr("リポジトリ", "Repositories")}</h3>
      <ErrorBox error={repos.error} onRetry={repos.reload} />
      {!repos.data && !repos.error && <Loading />}
      <div className="unit-repos">
        {(repos.data ?? []).map((r) => {
          const c = d.repos[r.repo];
          const b = branches[r.repo];
          const listId = `branches-${r.repo.replace(/[^a-zA-Z0-9]/g, "-")}`;
          return (
            <div key={r.repo} className={`unit-repo ${c ? "on" : ""}`}>
              <label className="unit-repo-name">
                <input
                  type="checkbox"
                  checked={!!c}
                  onChange={(e) => {
                    edit(toggleRepo(d, r.repo, e.target.checked));
                    if (e.target.checked) loadBranches(r.repo);
                  }}
                />
                <span className="mono ellipsis" title={r.displayPath}>
                  {r.repo}
                </span>
              </label>
              <span className="dim small ellipsis" title={tr("本線のクローンで開いているブランチ", "Branch open in the main clone")}>
                <Branch>{r.branch ?? "detached"}</Branch>
              </span>
              {c && (
                <>
                  <input
                    className="unit-repo-branch"
                    list={listId}
                    value={c.branch}
                    placeholder={d.branch.trim() || defaultBranch(d.slug)}
                    onChange={(e) => edit(setRepoChoice(d, r.repo, { branch: e.target.value }))}
                  />
                  <datalist id={listId}>
                    {branchCandidates(b?.local ?? [], b?.remote ?? []).map((x) => (
                      <option key={x} value={x} />
                    ))}
                  </datalist>
                  <label className="small unit-repo-detached" title={tr("同じブランチが本線のクローンなどで開かれているときに、ブランチを使わずそのコミットを開きます（読む・レビュー用。コミットするなら別ブランチで）", "When the branch is already open elsewhere, opens its commit without the branch (for reading or review; use another branch to commit)")}>
                    <input type="checkbox" checked={c.detached} onChange={(e) => edit(setRepoChoice(d, r.repo, { detached: e.target.checked }))} /> detached
                  </label>
                </>
              )}
            </div>
          );
        })}
        {repos.data && repos.data.length === 0 && <div className="dim small">{tr("リポジトリなし", "No repositories")}</div>}
      </div>
      {plan && <UnitPlanView plan={plan} />}
    </Modal>
  );
}

export function UnitPlanView({ plan }: { plan: any }) {
  return (
    <div className="notice" style={{ marginTop: 10 }}>
      <KV items={[[tr("作成先", "Location"), <span className="mono">{plan.displayPath}</span>]]} />
      <table className="tbl" style={{ marginTop: 6 }}>
        <thead>
          <tr>
            <th>{tr("フォルダ", "Folder")}</th>
            <th>{tr("ブランチ", "Branch")}</th>
            <th>{tr("方法", "Method")}</th>
            <th>{tr("基準", "Base")}</th>
          </tr>
        </thead>
        <tbody>
          {plan.repos.map((r: any) => (
            <tr key={r.repo}>
              <td className="mono">{r.folder}</td>
              <td className="mono">{r.branch}</td>
              <td>
                <Pill tone={r.problem ? "red" : MODE_TONE[r.mode]}>{r.modeLabel}</Pill>
                {r.problem && <div className="small" style={{ color: "var(--red)", marginTop: 4 }}>✗ {r.problem}</div>}
              </td>
              <td className="mono dim">{(r.baseCommit ?? "").slice(0, 10)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {plan.problems.map((p: string) => (
        <div key={p} className="small" style={{ color: "var(--red)" }}>
          ✗ {p}
        </div>
      ))}
      {plan.warnings.map((w: string) => (
        <div key={w} className="notice notice-amber small">
          {w}
        </div>
      ))}
    </div>
  );
}

export function UnitPanel({ projectId, projectName }: { projectId: string; projectName: string }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery(["units", "worktrees", "runs"], () => call<any>("unit_list", { projectId }), [projectId]);
  const [creating, setCreating] = useState(false);
  const [removing, setRemoving] = useState<any>(null);
  const units: any[] = q.data?.units ?? [];
  const importable: any[] = q.data?.importable ?? [];
  const homeId: string | null = q.data?.homeUnitId ?? null;
  const [moving, setMoving] = useState<any>(null);
  const setHome = async (unitId: string | null) => {
    try {
      await call("project_set_home", { id: projectId, unitId });
      toast("success", unitId ? tr("既定の作業フォルダにしました", "Made it the default working folder") : tr("既定を外しました", "Removed the default"));
      q.reload();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  return (
    <Card actions={<Button size="sm" icon="plus" title={tr(`作成先: ${q.data?.unitsRoot ?? "…"}`, `Location: ${q.data?.unitsRoot ?? "…"}`)} onClick={() => setCreating(true)}>{tr("作成", "Create")}</Button>}>
      <ErrorBox error={q.error} onRetry={q.reload} />
      {q.loading && !q.data && <Loading />}
      {q.data && units.length === 0 && <Empty title={tr("作業フォルダなし", "No working folders")} />}
      {units.length > 0 && (
        <table className="tbl tbl-wrap">
          <thead>
            <tr>
              <th>{tr("名前", "Name")}</th>
              <th>{tr("ブランチ", "Branch")}</th>
              <th>{tr("今やること", "Current focus")}</th>
              <th>{tr("作成", "Created")}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {units.map((u) => (
              <tr key={u.id}>
                <td>
                  <b title={u.displayPath}>{u.slug}</b> {u.id === homeId && <Pill tone="teal" title={tr("起動・新しい作業・外部アプリで開くときに使う作業フォルダ", "Used when starting sessions, new work, and opening in other apps")}>{tr("既定", "Default")}</Pill>} {u.liveRuns > 0 && <Pill tone="teal">{tr(<>稼働中 {u.liveRuns}</>, <>Running {u.liveRuns}</>)}</Pill>} {u.origin === "imported" && <Pill>{tr("読み込み", "Imported")}</Pill>} {!u.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
                </td>
                <td>
                  {u.repos.map((r: any) => (
                    <div key={r.worktreeId} className="small">
                      <span className="mono">{r.folder}</span> <Branch>{r.currentBranch ?? r.branch}</Branch>
                      {r.mode === "detached" && <Pill tone="amber">detached</Pill>}
                      {!r.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
                    </div>
                  ))}
                </td>
                <td className="small">{u.focus ? u.focus : <span className="dim">—</span>}</td>
                <td>
                  <span className="dim small nowrap">{fmtRelative(u.createdAt)}</span>
                </td>
                <td className="nowrap">
                  <div className="row" style={{ justifyContent: "flex-end" }}>
                    {u.id !== homeId && u.exists && (
                      <Button size="sm" variant="ghost" title={tr("起動・新しい作業・外部アプリで開くときに、この作業フォルダを使います", "Use this working folder when starting sessions, new work, and opening in other apps")} onClick={() => setHome(u.id)}>
                        {tr("既定にする", "Make default")}
                      </Button>
                    )}
                    <Button size="sm" variant="ghost" title={tr("別のプロジェクトの作業フォルダにします（ファイルは変えません）", "Makes it a working folder of another project (files are unchanged)")} onClick={() => setMoving(u)}>
                      {tr("移す", "Move")}
                    </Button>
                    <OpenInMenu target={`unit:${u.id}`} compact />
                    <ViewOpenMenu label={tr("変更", "Changes")} view={{ type: "changes", target: `unit:${u.id}`, label: tr(`作業フォルダ ${u.slug}`, `Working folder ${u.slug}`), projectId, projectName }} />
                    <Button
                      size="sm"
                      variant="danger"
                      onClick={async () => {
                        try {
                          setRemoving({ u, check: await call("unit_check_remove", { id: u.id }) });
                        } catch (e) {
                          toast("error", errorMessage(e));
                        }
                      }}
                    >
                      {tr("片付ける", "Clean up")}
                    </Button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {importable.length > 0 && (
        <>
          <h3 style={{ margin: "12px 0 6px" }}><Hint text={tr("作成先にある未登録の作業フォルダ。読み込んでもファイルは変更しません", "Unregistered working folders found at the location. Importing doesn't change any files")}>{tr("未登録", "Unregistered")}</Hint></h3>
          {importable.map((t) => (
            <div key={t.slug} className="row small" style={{ padding: "4px 0" }}>
              <b>{t.slug}</b>
              <span className="dim ellipsis grow">{t.repos.map((r: any) => `${r.folder}: ${r.branch}`).join(tr("・", " · "))}</span>
              <Button
                size="sm"
                onClick={async () => {
                  try {
                    await call("unit_import", { projectId, slug: t.slug });
                    toast("success", tr(`作業フォルダ「${t.slug}」を読み込みました`, `Imported working folder “${t.slug}”`));
                  } catch (e) {
                    toast("error", errorMessage(e));
                  }
                }}
              >
                {tr("読み込む", "Import")}
              </Button>
            </div>
          ))}
        </>
      )}
      {creating && <CreateUnit projectId={projectId} homeDefault={!homeId} onClose={() => setCreating(false)} onCreated={() => q.reload()} />}
      {moving && <MoveUnit u={moving} onClose={() => setMoving(null)} />}
      {removing && <RemoveUnit u={removing.u} check={removing.check} onClose={() => setRemoving(null)} />}
    </Card>
  );
}

/** 作業フォルダを別のプロジェクトへ移す（DEC-20261203-read-only-main-clone）。移せるのは、作業フォルダのリポジトリをすべて含むプロジェクトだけ */
function MoveUnit({ u, onClose }: { u: any; onClose: () => void }) {
  const toast = useUi((s) => s.toast);
  const targets = useQuery([], () => call<any>("unit_move_targets", { id: u.id }), [u.id]);
  const list: any[] = targets.data?.projects ?? [];
  const [to, setTo] = useState("");
  const chosen = to || list[0]?.id || "";
  return (
    <Modal
      title={tr(`${u.slug} を移す`, `Move ${u.slug}`)}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button
            variant="primary"
            disabled={!chosen}
            onClick={async () => {
              try {
                await call("unit_move", { id: u.id, projectId: chosen });
                const name = list.find((p) => p.id === chosen)?.displayName ?? "";
                toast("success", tr(`「${u.slug}」を「${name}」へ移しました`, `Moved “${u.slug}” to “${name}”`));
                onClose();
              } catch (e) {
                toast("error", errorMessage(e));
              }
            }}
          >
            {tr("移す", "Move")}
          </Button>
        </>
      }
    >
      <ErrorBox error={targets.error} onRetry={targets.reload} />
      {!targets.data && !targets.error && <Loading />}
      {targets.data && list.length === 0 && <Empty title={tr("移せるプロジェクトなし", "No project to move it to")}>{tr("作業フォルダのリポジトリをすべて含むプロジェクトにだけ移せます", "It can only move to a project that has all of its repositories")}</Empty>}
      {list.length > 0 && (
        <Field label={tr("移す先", "Move to")} hint={tr("登録先だけを変えます。ファイル・作業フォルダ・ブランチはそのままです。動いているセッションがあると移せません", "Only changes where it's registered. Files, working folders, and branches stay. Can't move while sessions are running")}>
          <select value={chosen} onChange={(e) => setTo(e.target.value)}>
            {list.map((p) => (
              <option key={p.id} value={p.id}>
                {p.displayName}
              </option>
            ))}
          </select>
        </Field>
      )}
    </Modal>
  );
}

function RemoveUnit({ u, check, onClose }: { u: any; check: any; onClose: () => void }) {
  const toast = useUi((s) => s.toast);
  return (
    <Modal
      title={tr(`${u.slug} を片付ける`, `Clean up ${u.slug}`)}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button
            variant="danger"
            disabled={!check.canRemove}
            busyLabel={tr("片付けています…", "Cleaning up…")}
            onClick={async () => {
              try {
                const r = await call<any>("unit_remove", { id: u.id });
                toast("success", tr(`片付けました（config は ${r.archivedTo ?? ".archive"} に残し、ブランチは残しています）`, `Cleaned up (config kept in ${r.archivedTo ?? ".archive"}; branches kept)`));
                onClose();
              } catch (e) {
                toast("error", errorMessage(e));
              }
            }}
          >
            {tr("片付ける", "Clean up")}
          </Button>
        </>
      }
    >
      <KV items={[[tr("場所", "Location"), <span className="mono">{check.displayPath}</span>], ["config", <span className="mono">{check.archiveTo}</span>]]} />
      <table className="tbl" style={{ marginTop: 8 }}>
        <thead>
          <tr>
            <th>{tr("フォルダ", "Folder")}</th>
            <th>{tr("ブランチ", "Branch")}</th>
            <th className="num">{tr("未コミット", "Uncommitted")}</th>
            <th className="num">{tr("未push", "Unpushed")}</th>
          </tr>
        </thead>
        <tbody>
          {check.repos.map((r: any) => (
            <tr key={r.folder}>
              <td className="mono">{r.folder}</td>
              <td className="mono">{r.currentBranch ?? r.branch}</td>
              <td className="num">{r.exists ? r.dirty ?? "?" : "—"}</td>
              <td className="num">{r.exists ? r.unpushed ?? "?" : "—"}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {check.canRemove ? (
        <p className="dim small">{tr("ブランチは残ります", "Branches are kept")}</p>
      ) : (
        <div className="notice notice-amber" style={{ marginTop: 10 }}>
          {check.blockers.join(tr("、", ", "))}
        </div>
      )}
    </Modal>
  );
}
