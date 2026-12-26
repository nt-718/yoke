// プレイブック（作業の進め方の型。DEC-20261216-playbooks）：段・終わりの条件・エージェント・頼むことのひな形。
// 手順の本文は持たず、段からスキルを参照する。「新しい作業」で選ぶとタスクへ写し、計画の「残り」に段が入る。
import { tr } from "../../../shared/i18n";
import { useEffect, type ReactNode } from "react";
import { call } from "../../../shared/api/ipc";
import { useQuery } from "../../../shared/api/useQuery";
import { useUi } from "../../../app/navigation/store";
import { askDiscard } from "../../../shared/confirm";
import { useDrafts, useViewState } from "../../../shared/drafts";
import { notifyOnFail, toastError } from "../../../shared/notify";
import { Button, Card, Empty, ErrorBox, Field, Loading, Pill } from "../../../shared/ui";
import { PageHead } from "../../../app/window/PageHead";
import { fmtRelative } from "../../../shared/format";
import { EMPTY_PLAYBOOK, EMPTY_STEP, formOf, samePlaybook, type PForm, type PStep } from "./model";
import { StepManaged } from "./StepManaged";

const NEW = "new";

export function Playbooks({ head }: { head: ReactNode }) {
  // 検索・選択中のものは画面を離れても保持する
  const [q, setQ] = useViewState("playbooks.q", "");
  const [archived, setArchived] = useViewState("playbooks.archived", false);
  const [sel, setSel] = useViewState<string | null>("playbooks.sel", null);
  const drafts = useDrafts((s) => s.drafts);
  const list = useQuery(["playbooks", "skills", "profiles"], () => call<any[]>("playbook_list", { filter: { q: q || null, includeArchived: archived } }), [q, archived]);
  return (
    <div className="content content-three">
      <PageHead>
        {head}
        <label className="toggle small">
          <input type="checkbox" checked={archived} onChange={(e) => setArchived(e.target.checked)} /> {tr("アーカイブ済み", "Archived")}
        </label>
        <Button variant="primary" icon="plus" title={tr("作業の進め方（工程・終わりの条件）を作ります", "Creates how a piece of work proceeds (steps and done-when conditions)")} onClick={() => setSel(NEW)}>
          {tr("作成", "Create")}
        </Button>
      </PageHead>
      <div className="three">
        <div>
          <input type="search" placeholder={tr("検索", "Search")} value={q} onChange={(e) => setQ(e.target.value)} style={{ marginBottom: 8 }} />
          <ErrorBox error={list.error} onRetry={list.reload} />
          {list.data && list.data.length === 0 && <Empty title={tr("なし", "None")} />}
          <div className="listing">
            {drafts[`playbook:${NEW}`] && (
              <div className={`list-item ${sel === NEW ? "on" : ""}`} onClick={() => setSel(NEW)}>
                <div className="row">
                  <b className="ellipsis grow">{drafts[`playbook:${NEW}`].label}</b>
                  <Pill tone="amber">{tr("未保存", "Unsaved")}</Pill>
                </div>
              </div>
            )}
            {(list.data ?? []).map((b) => (
              <div key={b.id} className={`list-item ${sel === b.id ? "on" : ""}`} onClick={() => setSel(b.id)}>
                <div className="row">
                  <b className="ellipsis grow">{b.name}</b>
                  {drafts[`playbook:${b.id}`] && <Pill tone="amber">{tr("未保存", "Unsaved")}</Pill>}
                  <span className="dim small nowrap">{fmtRelative(b.updatedAt)}</span>
                </div>
                <div className="dim small ellipsis">{b.useWhen || "—"}</div>
                <div className="row row-wrap small" style={{ marginTop: 3 }}>
                  <Pill tone="info">{tr(`工程 ${b.stepCount}`, `Steps ${b.stepCount}`)}</Pill>
                  {b.profileName && <Pill tone="teal">{b.profileName}</Pill>}
                  {b.steps.some((s: any) => s.skillMissing || s.skillArchived) && <Pill tone="amber">{tr("スキルなし", "Skill missing")}</Pill>}
                  {b.archivedAt && <Pill>{tr("アーカイブ済み", "Archived")}</Pill>}
                </div>
              </div>
            ))}
          </div>
        </div>
        <div>{sel === NEW ? <PlaybookEditor key={NEW} b={null} onCreated={setSel} /> : sel ? <PlaybookDetail key={sel} id={sel} /> : (
          <>
            {(list.data ?? []).length > 0 && <Empty title={tr("未選択", "Nothing selected")} />}
            <p className="dim small" style={{ marginTop: 10 }}>
              {tr("「新しい作業」で選ぶと、工程が計画の「残り」に入ります。手順の中身はスキルに書き、工程から選びます。", "Choose one in New work to put its steps into the plan's “Next”. Write the how-to in skills and pick them from steps.")}
            </p>
            <p className="dim small">{tr("よくある作業の型は最初から入っています。自由に直せます。使わないものはアーカイブしてください。", "Playbooks for common work are included. Edit them freely, and archive the ones you don't use.")}</p>
          </>
        )}</div>
      </div>
    </div>
  );
}

function PlaybookDetail({ id }: { id: string }) {
  const q = useQuery(["playbooks", "skills", "profiles"], () => call<any>("playbook_get", { id }), [id]);
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Loading />;
  return <PlaybookEditor b={q.data} />;
}

function PlaybookEditor({ b, onCreated }: { b: any | null; onCreated?: (id: string) => void }) {
  const toast = useUi((s) => s.toast);
  const skills = useQuery(["skills"], () => call<any[]>("skill_list", { filter: {} }), []);
  const agents = useQuery(["profiles"], () => call<any[]>("profile_list", {}), []);
  // 編集内容は画面を移動しても残す（保存・破棄するまで）
  const draftKey = `playbook:${b?.id ?? NEW}`;
  const draft = useDrafts((s) => s.drafts[draftKey]);
  const putDraft = useDrafts((s) => s.put);
  const dropDraft = useDrafts((s) => s.drop);
  const loaded: PForm = b ? formOf(b) : EMPTY_PLAYBOOK;
  const form: PForm = (draft?.value as PForm | undefined) ?? loaded;
  const stale = !!b && !!draft && draft.baseRevision !== b.revision;
  const dirty = !!draft && !samePlaybook(draft.value, loaded);
  useEffect(() => {
    if (draft && !stale && samePlaybook(draft.value, loaded)) dropDraft(draftKey);
  });
  const set = (patch: Partial<PForm>) => {
    const next = { ...form, ...patch };
    if (samePlaybook(next, loaded) && !stale) return dropDraft(draftKey);
    putDraft(draftKey, { value: next, baseRevision: draft ? draft.baseRevision : (b?.revision ?? null), baseHash: null, label: next.name.trim() || b?.name || tr("新しいプレイブック", "New playbook"), screen: "playbooks" });
  };
  const setStep = (i: number, patch: Partial<PStep>) => set({ steps: form.steps.map((s, j) => (j === i ? { ...s, ...patch } : s)) });
  const move = (i: number, d: -1 | 1) => {
    const steps = [...form.steps];
    [steps[i], steps[i + d]] = [steps[i + d], steps[i]];
    set({ steps });
  };
  const save = async () => {
    const saving = form;
    try {
      if (!b) {
        const r = await call<any>("playbook_create", { value: saving });
        dropDraft(draftKey);
        onCreated?.(r.id);
        toast("success", tr("作成しました", "Created"));
        return;
      }
      const r = await call<any>("playbook_save", { id: b.id, value: saving, expectedRevision: draft?.baseRevision ?? b.revision });
      // 保存を待つ間に追加で編集した内容は残し、次の保存の基準だけ更新する
      const cur = useDrafts.getState().drafts[draftKey];
      if (!cur || samePlaybook(cur.value, saving)) dropDraft(draftKey);
      else putDraft(draftKey, { ...cur, baseRevision: r.revision });
      toast("success", tr("保存しました（始めた作業には影響しません）", "Saved (work already started isn't affected)"));
    } catch (e) {
      toastError(e);
    }
  };
  const archive = () =>
    notifyOnFail(call("playbook_archive", { id: b.id, expectedRevision: b.revision, archived: !b.archivedAt })).then((r) => {
      if (r) toast("success", b.archivedAt ? tr("アーカイブを解除しました", "Restored from the archive") : tr("アーカイブしました（始めた作業はそのまま）", "Archived (work already started is unchanged)"));
    });
  const skillOptions = (skills.data ?? []).filter((s) => !s.archivedAt || form.steps.some((st) => st.skillId === s.id));
  const canSave = !!form.name.trim() && form.steps.some((s) => s.text.trim() || s.skillId) && (dirty || !b);
  return (
    <Card title={b ? b.name : tr("新しいプレイブック", "New playbook")} actions={b ? <Pill>r{b.revision}</Pill> : undefined}>
      {stale && (
        <div className="notice notice-amber small" style={{ marginBottom: 8 }}>
          {tr(<>別の場所で更新（r{draft?.baseRevision} → r{b.revision}）</>, <>Updated elsewhere (r{draft?.baseRevision} → r{b.revision})</>)}
        </div>
      )}
      <Field label={tr("名前", "Name")}>
        <input value={form.name} placeholder={tr("不具合を直す", "Fix a bug")} onChange={(e) => set({ name: e.target.value })} />
      </Field>
      <Field label={tr("使う場面", "Use when")} hint={tr("「新しい作業」で選ぶときの説明", "Shown when choosing it in New work")}>
        <input value={form.useWhen} placeholder={tr("再現できる不具合を直すとき", "When fixing a bug you can reproduce")} onChange={(e) => set({ useWhen: e.target.value })} />
      </Field>
      <Field label={tr("工程", "Steps")} hint={tr("上から順に計画の「残り」に入ります。各工程の終わりの条件を満たしてから次へ進みます", "They go into the plan's “Next” in order. Each step moves on after its done-when condition is met")} group>
        <div className="playbook-steps">
          {form.steps.map((s, i) => (
            <div key={i} className="playbook-step">
              <span className="dim small playbook-step-no">{i + 1}</span>
              <div className="grow">
                <input value={s.text} placeholder={tr("やること（例：失敗するテストで再現する）", "What to do (e.g. reproduce it with a failing test)")} onChange={(e) => setStep(i, { text: e.target.value })} aria-label={tr(`段 ${i + 1}`, `Step ${i + 1}`)} />
                <div className="playbook-step-fields">
                  <span className="dim small">{tr("終わり", "Done when")}</span>
                  <textarea rows={2} value={s.doneWhen} placeholder={tr("例：テストが失敗する", "e.g. the test fails")} onChange={(e) => setStep(i, { doneWhen: e.target.value.replace(/\n/g, " ") })} aria-label={tr("終わりの条件", "Done when")} />
                  <span className="dim small">{tr("スキル", "Skill")}</span>
                  <select value={s.skillId} onChange={(e) => setStep(i, { skillId: e.target.value })} aria-label={tr("スキル", "Skill")}>
                    <option value="">{tr("スキルなし", "No skill")}</option>
                    {skillOptions.map((k) => (
                      <option key={k.id} value={k.id}>
                        {k.name}
                        {k.archivedAt ? tr("（アーカイブ済み）", " (archived)") : ""}
                      </option>
                    ))}
                    {s.skillId && !skillOptions.some((k) => k.id === s.skillId) && <option value={s.skillId}>{tr("（見つかりません）", "(not found)")}</option>}
                  </select>
                </div>
                <StepManaged s={s} first={i === 0} agents={agents.data ?? []} onChange={(patch) => setStep(i, patch)} />
              </div>
              <div className="playbook-step-ops">
                <Button size="sm" variant="ghost" title={tr("上へ", "Move up")} disabled={i === 0} onClick={() => move(i, -1)}>
                  ↑
                </Button>
                <Button size="sm" variant="ghost" title={tr("下へ", "Move down")} disabled={i === form.steps.length - 1} onClick={() => move(i, 1)}>
                  ↓
                </Button>
                <Button size="sm" variant="ghost" title={tr("外す", "Remove")} disabled={form.steps.length === 1} onClick={() => set({ steps: form.steps.filter((_, j) => j !== i) })}>
                  ×
                </Button>
              </div>
            </div>
          ))}
          <Button size="sm" icon="plus" disabled={form.steps.length >= 30} onClick={() => set({ steps: [...form.steps, EMPTY_STEP] })}>
            {tr("工程を足す", "Add step")}
          </Button>
        </div>
      </Field>
      <Field label={tr("終わりの条件", "Done when")} hint={tr("作業全体の終わり。計画の「Done when」に入ります", "When the whole work is done. Goes into the plan's “Done when”")}>
        <textarea rows={2} value={form.doneWhen} placeholder={tr("テストが通り、直したことを再現手順で確かめた", "Tests pass and the fix is confirmed with the reproduction steps")} onChange={(e) => set({ doneWhen: e.target.value })} />
      </Field>
      <Field label={tr("頼むことのひな形", "Request template")} hint={tr("「新しい作業」の頼むことが空のときに入ります", "Filled into New work's request when it's empty")}>
        <textarea rows={4} value={form.request} onChange={(e) => set({ request: e.target.value })} />
      </Field>
      <Field label={tr("エージェント", "Agent")} hint={tr("「新しい作業」でエージェントが既定のときに選びます", "Selected in New work when the agent is left as the default")}>
        <select value={form.profileId} onChange={(e) => set({ profileId: e.target.value })}>
          <option value="">{tr("指定しない", "None")}</option>
          {(agents.data ?? []).map((a) => (
            <option key={a.id} value={a.id}>
              {a.name}
            </option>
          ))}
          {form.profileId && agents.data && !agents.data.some((a) => a.id === form.profileId) && <option value={form.profileId}>{tr("（見つかりません）", "(not found)")}</option>}
        </select>
      </Field>
      <div className="row">
        <Button variant="primary" onClick={save} disabled={!canSave}>
          {b ? tr("保存", "Save") : tr("作成", "Create")}
        </Button>
        {dirty && (
          <>
            <span className="small" style={{ color: "var(--amber)" }} title={tr("画面を移動しても残ります", "Kept when you switch screens")}>
              {tr("未保存", "Unsaved")}
            </span>
            <Button
              size="sm"
              variant="ghost"
              onClick={async () => {
                if (await askDiscard(form.name || tr("新しいプレイブック", "New playbook"))) dropDraft(draftKey);
              }}
            >
              {tr("破棄", "Discard")}
            </Button>
          </>
        )}
        <div className="spacer" />
        {b && (
          <span className="dim small nowrap" title={tr("このプレイブックで始めた、アーカイブしていないタスク", "Unarchived tasks started with this playbook")}>
            {tr(`タスク ${b.taskCount}`, `Tasks ${b.taskCount}`)}
          </span>
        )}
        {b && (
          <Button size="sm" onClick={archive}>
            {b.archivedAt ? tr("戻す", "Restore") : tr("アーカイブ", "Archive")}
          </Button>
        )}
      </div>
    </Card>
  );
}
