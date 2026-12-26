// S05 ルール・メモリ：左に種類/範囲/タグ、中央に一覧、右にMarkdownエディタ・履歴・出典・反映先。
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { call, errorMessage, IpcError } from "../../../shared/api/ipc";
import { toastError } from "../../../shared/notify";
import { useQuery } from "../../../shared/api/useQuery";
import { useUi } from "../../../app/navigation/store";
import { askDiscard } from "../../../shared/confirm";
import { sameFields, useDrafts, useViewState } from "../../../shared/drafts";
import { Button, Card, Empty, ErrorBox, Field, Hint, KV, LineDiffView, Loading, MarkdownFile, Modal, Pill, Tabs, Toggle } from "../../../shared/ui";
import { PageHead } from "../../../app/window/PageHead";
import { ADAPTER, DEPLOY_STATE, KNOWLEDGE_KIND, SCOPE, VERIFICATION, fmtRelative, fmtTime, shortHash } from "../../../shared/format";
import { tr } from "../../../shared/i18n";

/** ルールとメモリは別のタブ（DEC-20261129-ai-entry-and-library）。ネイティブ自動メモリはメモリに含める */
export type KnowledgeGroup = "rule" | "memory";
export function groupOf(kind: string): KnowledgeGroup {
  return kind === "rule" ? "rule" : "memory";
}

export function Knowledge({ group, head }: { group: KnowledgeGroup; head: ReactNode }) {
  const navigate = useUi((s) => s.navigate);
  const toast = useUi((s) => s.toast);
  // 絞り込み・選択中の項目は画面を離れても保持する（承認待ちへの対応から戻ったときに同じ場所へ戻る）
  const [kind, setKind] = useViewState(`knowledge.${group}.kind`, "");
  const [scope, setScope] = useViewState(`knowledge.${group}.scope`, "");
  const [tag, setTag] = useViewState(`knowledge.${group}.tag`, "");
  const [status, setStatus] = useViewState(`knowledge.${group}.status`, "");
  const [archived, setArchived] = useViewState(`knowledge.${group}.archived`, false);
  const [qtext, setQ] = useViewState(`knowledge.${group}.q`, "");
  const [sel, setSel] = useViewState<string | "new" | null>(`knowledge.${group}.sel`, null);
  const drafts = useDrafts((s) => s.drafts);
  const [nativeOpen, setNativeOpen] = useState(false);
  const [packOpen, setPackOpen] = useState(false);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  const list = useQuery(
    ["knowledge"],
    // ルールは種類で絞る。メモリは「メモリ」と「ネイティブ自動メモリ」なので、読んでから分ける
    async () => (await call<any[]>("knowledge_list", { filter: { kind: group === "rule" ? "rule" : kind || null, scopeKind: scope || null, tag: tag || null, verificationStatus: status || null, includeArchived: archived, q: qtext || null } })).filter((i) => groupOf(i.kind) === group),
    [group, kind, scope, tag, status, archived, qtext],
  );
  // コンテキストパックはルールとメモリの両方から選ぶ
  const all = useQuery(["knowledge"], () => (packOpen ? call<any[]>("knowledge_list", { filter: {} }) : Promise.resolve([])), [packOpen]);
  // 作成・登録した項目の種類が別のタブのものなら、そのタブで開く
  const openItem = async (id: string) => {
    const g = await call<any>("knowledge_get", { id }).then((d) => groupOf(d.kind), () => group);
    useDrafts.getState().setView(`knowledge.${g}.sel`, id);
    if (g !== group) navigate({ screen: "knowledge", id: g });
  };
  const allTags = useMemo(() => Array.from(new Set((list.data ?? []).flatMap((i) => i.tags ?? []))).sort(), [list.data]);
  const F = ({ value, cur, set, label }: { value: string; cur: string; set: (v: string) => void; label: string }) => (
    <button className={`filter-btn ${cur === value ? "on" : ""}`} onClick={() => set(value)}>
      {label}
    </button>
  );
  return (
    <div className="content content-three">
      <PageHead>
        {head}
        <Button variant="ghost" title={tr("選んだルール・メモリをまとめて、端末へ貼り付けます", "Pastes the selected rules and memory into a terminal together")} onClick={() => setPackOpen(true)}>
          {tr("パック", "Pack")}
        </Button>
        <Button title={tr("既存のファイルを参照します（コピーしません）", "References an existing file (doesn't copy it)")} onClick={() => setNativeOpen(true)}>
          {tr("登録", "Register")}
        </Button>
        <Button variant="primary" icon="plus" onClick={() => setSel("new")}>
          {drafts[`knowledge:new:${group}`] ? tr("作成中", "Draft") : tr("作成", "Create")}
        </Button>
      </PageHead>
      <div className="three">
        <div>
          {group === "memory" && (
            <div className="filter-group">
              <h4>{tr("種類", "Type")}</h4>
              <F value="" cur={kind} set={setKind} label={tr("すべて", "All")} />
              {Object.entries(KNOWLEDGE_KIND).filter(([k]) => k !== "rule").map(([k, v]) => (
                <F key={k} value={k} cur={kind} set={setKind} label={v} />
              ))}
            </div>
          )}
          <div className="filter-group">
            <h4>{tr("範囲", "Scope")}</h4>
            <F value="" cur={scope} set={setScope} label={tr("すべて", "All")} />
            {Object.entries(SCOPE).map(([k, v]) => (
              <F key={k} value={k} cur={scope} set={setScope} label={v} />
            ))}
          </div>
          <div className="filter-group">
            <h4>{tr("状態", "Status")}</h4>
            <F value="" cur={status} set={setStatus} label={tr("すべて", "All")} />
            {Object.entries(VERIFICATION).map(([k, v]) => (
              <F key={k} value={k} cur={status} set={setStatus} label={v} />
            ))}
          </div>
          {allTags.length > 0 && (
            <div className="filter-group">
              <h4>{tr("タグ", "Tags")}</h4>
              <F value="" cur={tag} set={setTag} label={tr("すべて", "All")} />
              {allTags.map((t) => (
                <F key={t} value={t} cur={tag} set={setTag} label={`#${t}`} />
              ))}
            </div>
          )}
          <label className="toggle small">
            <input type="checkbox" checked={archived} onChange={(e) => setArchived(e.target.checked)} /> {tr("アーカイブ済み", "Archived")}
          </label>
        </div>
        <div>
          <input type="search" placeholder={tr("検索", "Search")} value={qtext} onChange={(e) => setQ(e.target.value)} style={{ marginBottom: 8 }} />
          <ErrorBox error={list.error} onRetry={list.reload} />
          {list.data && list.data.length === 0 && <Empty title={tr("なし", "None")} />}
          <div className="listing">
            {(list.data ?? []).map((i) => (
              <div key={i.id} className={`list-item ${sel === i.id ? "on" : ""}`} onClick={() => setSel(i.id)}>
                <div className="row">
                  <b className="ellipsis grow">{i.title}</b>
                  {drafts[`knowledge:${i.id}`] && <Pill tone="amber" title={tr("未保存の編集があります（保存するまでファイルは変わりません）", "You have unsaved changes (the file doesn't change until you save)")}>{tr("未保存", "Unsaved")}</Pill>}
                  <span className="dim small nowrap">{fmtRelative(i.updatedAt)}</span>
                </div>
                <div className="row row-wrap small" style={{ marginTop: 3 }}>
                  <span className="dim">{SCOPE[i.scopeKind]}</span>
                  {i.kind === "native_auto_memory" && <Pill>{tr("自動", "Auto")}</Pill>}
                  {i.autoApply && <Pill tone="teal" title={alwaysHint(i.scopeKind)}>{tr("常に", "Always")}</Pill>}
                  {i.delivery === "on_demand" && <Pill title={tr("名前と説明だけを渡し、本文は必要なときに読ませます", "Only the name and description are passed; the body is read when needed")}>{tr("必要なとき", "When needed")}</Pill>}
                  {i.verificationStatus !== "confirmed" && <Pill tone={i.verificationStatus === "needs_review" ? "amber" : "muted"}>{VERIFICATION[i.verificationStatus]}</Pill>}
                  {i.readOnly && <Pill>{tr("読取専用", "Read-only")}</Pill>}
                  {i.sourceKind === "native_reference" && <Pill>{tr("既存ファイル", "Existing file")}</Pill>}
                  {i.externalChange && <Pill tone="amber">{i.externalChange === "deleted" ? tr("原本なし", "Original missing") : tr("外部で変更", "Changed externally")}</Pill>}
                  {i.deployments > 0 && <Pill tone="teal">{tr(<>配置 {i.deployments}</>, <>Deployed {i.deployments}</>)}</Pill>}
                  {i.archivedAt && <Pill>{tr("アーカイブ済み", "Archived")}</Pill>}
                </div>
              </div>
            ))}
          </div>
        </div>
        <div>
          {sel === null && <Empty title={tr("未選択", "Nothing selected")} />}
          {sel === "new" && <Editor key="new" id={null} newKind={group} projects={projects.data ?? []} onCreated={openItem} />}
          {sel && sel !== "new" && <Editor key={sel} id={sel} newKind={group} projects={projects.data ?? []} onCreated={openItem} />}
        </div>
      </div>
      {nativeOpen && <NativeRegister projects={projects.data ?? []} onClose={() => setNativeOpen(false)} onDone={(id) => { setNativeOpen(false); void openItem(id); }} />}
      {packOpen && <PackModal items={all.data ?? []} onClose={() => setPackOpen(false)} toast={toast} />}
    </div>
  );
}

// autoApply・delivery・useWhen：常に渡す・渡し方・使う場面（DEC-20261205-layered-knowledge）
type KForm = { title: string; body: string; kind: string; scopeKind: string; scopeId: string | null; tags: string; verificationStatus: string; sourceReference: string; autoApply: boolean; delivery: string; useWhen: string };

function formOf(d: any): KForm {
  return { title: d.title, body: d.body ?? "", kind: d.kind, scopeKind: d.scopeKind, scopeId: d.scopeId, tags: (d.tags ?? []).join(", "), verificationStatus: d.verificationStatus, sourceReference: d.sourceReference ?? "", autoApply: !!d.autoApply, delivery: d.delivery ?? "always", useWhen: d.useWhen ?? "" };
}

function newForm(projects: any[], kind: KnowledgeGroup): KForm {
  return { title: "", body: "", kind, scopeKind: "project", scopeId: projects[0]?.id ?? null, tags: "", verificationStatus: "draft", sourceReference: "", autoApply: false, delivery: "always", useWhen: "" };
}

/** 「常に渡す」の範囲の説明（DEC-20261205-layered-knowledge） */
function alwaysHint(scopeKind: string): string {
  if (scopeKind === "personal") return tr("yoke から起動するすべてのセッションに渡します（エージェントで選ばなくても）", "Passed to every session launched from yoke (even if no agent selects it)");
  if (scopeKind === "task") return tr("このタスクのセッションに渡します", "Passed to this task's sessions");
  return tr("このプロジェクトのセッションに渡します（エージェントで選ばなくても）", "Passed to this project's sessions (even if no agent selects it)");
}

function Editor({ id, newKind, projects, onCreated }: { id: string | null; newKind: KnowledgeGroup; projects: any[]; onCreated: (id: string) => void }) {
  const newKey = `new:${newKind}`;
  const toast = useUi((s) => s.toast);
  const q = useQuery(["knowledge"], () => (id ? call<any>("knowledge_get", { id }) : Promise.resolve(null)), [id]);
  const [tab, setTab] = useViewState<"edit" | "preview" | "history" | "deploy">(`knowledge.tab.${id ?? newKey}`, "edit");
  // 編集内容は画面を移動しても残す（保存・破棄するまで）。編集開始時のhash/revisionも一緒に持ち、保存時の競合検出に使う
  const draftKey = `knowledge:${id ?? newKey}`;
  const draft = useDrafts((s) => s.drafts[draftKey]);
  const putDraft = useDrafts((s) => s.put);
  const dropDraft = useDrafts((s) => s.drop);
  const [conflict, setConflict] = useState<any>(null);
  const [deploy, setDeploy] = useState(false);
  const d = q.data;
  const loaded: KForm | null = id ? (d ? formOf(d) : null) : newForm(projects, newKind);
  const form: KForm | null = (draft?.value as KForm | undefined) ?? loaded;
  const dirty = !!draft && !sameFields(draft.value, loaded);
  const base = { hash: draft ? draft.baseHash : (d?.fileHash ?? null), revision: draft ? draft.baseRevision : (d?.revision ?? null) };
  const staleBase = !!draft && !!d && draft.baseRevision !== null && draft.baseRevision !== d.revision;
  const setForm = (f: KForm) => {
    // 読み込んだ内容と同じに戻したら下書きを消す（未保存表示を残さない）
    if (sameFields(f, loaded) && !staleBase) return dropDraft(draftKey);
    putDraft(draftKey, { value: f, baseRevision: base.revision, baseHash: base.hash, label: f.title.trim() || tr("新しい項目", "New item"), screen: "knowledge" });
  };
  const discard = async () => {
    if (await askDiscard(form?.title ?? "")) dropDraft(draftKey);
  };
  useEffect(() => {
    // 再読込で内容が一致した（競合解消で現在の内容を読み込んだ等）下書きは残さない
    if (draft && loaded && !staleBase && sameFields(draft.value, loaded)) dropDraft(draftKey);
  });
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!form || (id && !d)) return <Loading />;
  const payload = (expectedHash?: string | null, body = form.body) => ({
    id: id ?? undefined,
    title: form.title,
    body,
    kind: form.kind,
    scopeKind: form.scopeKind,
    scopeId: form.scopeKind === "personal" ? null : form.scopeId,
    tags: form.tags.split(",").map((s: string) => s.trim()).filter(Boolean),
    verificationStatus: form.verificationStatus,
    sourceReference: form.sourceReference || null,
    autoApply: !!form.autoApply,
    delivery: form.delivery ?? "always",
    useWhen: (form.useWhen ?? "").trim() || null,
    expectedHash: expectedHash ?? undefined,
    expectedRevision: d?.revision,
  });
  // 保存を待つ間に追加で編集した内容は残し、次回の保存の基準だけ更新する
  const afterSave = (r: any, saved: KForm) => {
    const cur = useDrafts.getState().drafts[draftKey];
    if (!cur || sameFields(cur.value, saved)) dropDraft(draftKey);
    else putDraft(draftKey, { ...cur, baseHash: r.fileHash, baseRevision: r.revision });
  };
  const save = async () => {
    const saving = form;
    try {
      const r = await call<any>("knowledge_save", { request: payload(base.hash) });
      toast("success", tr("保存しました", "Saved"));
      if (!id) {
        dropDraft(draftKey);
        onCreated(r.id);
      } else afterSave(r, saving);
    } catch (e) {
      if (e instanceof IpcError && e.code === "CONFLICT" && id && base.revision !== null) {
        setConflict(await call("knowledge_conflict", { id, baseRevision: base.revision }));
      } else toast("error", errorMessage(e));
    }
  };
  const readOnly = d?.readOnly;
  return (
    <Card
      title={id ? d.title : newKind === "rule" ? tr("新しいルール", "New rule") : tr("新しいメモリ", "New memory")}
      actions={
        id && (
          <>
            <Pill>r{d.revision}</Pill>
            {!d.inSync && d.fileExists && <Pill tone="amber" title={tr("索引と原本が一致していません", "The index doesn't match the original")}>{tr("不一致", "Mismatch")}</Pill>}
          </>
        )
      }
    >
      {d?.externalChange && (
        <div className="notice notice-amber small" style={{ marginTop: 8 }}>
          {d.externalChange === "deleted" ? tr("原本なし", "Original missing") : tr(`外部で変更 → r${d.revision}（${fmtTime(d.externalChange)}）`, `Changed externally → r${d.revision} (${fmtTime(d.externalChange)})`)}
        </div>
      )}
      {readOnly && (
        <div className="notice small" style={{ marginTop: 8 }}>
          <Pill>{tr("読取専用", "Read-only")}</Pill>{" "}
          <Button size="sm" onClick={() => call<any>("knowledge_copy_to_managed", { id }).then((r) => { toast("success", tr("コピーを作成しました", "Created a copy")); onCreated(r.id); })}>
            {tr("複製", "Duplicate")}
          </Button>
        </div>
      )}
      <Tabs
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "edit", label: tr("編集", "Edit") },
          { id: "preview", label: tr("プレビュー", "Preview") },
          ...(id ? [{ id: "history" as const, label: tr("履歴", "History") }, { id: "deploy" as const, label: tr("反映先", "Applied to") }] : []),
        ]}
      />
      {tab === "edit" && (
        <>
          {staleBase && (
            <div className="notice notice-amber small" style={{ marginBottom: 8 }}>
              {tr(<>別の場所で更新（r{draft?.baseRevision} → r{d.revision}）</>, <>Updated elsewhere (r{draft?.baseRevision} → r{d.revision})</>)}
            </div>
          )}
          <Field label={tr("タイトル", "Title")}>
            <input value={form.title} disabled={readOnly} onChange={(e) => setForm({ ...form, title: e.target.value })} />
          </Field>
          <div className="grid grid-2 grid-fields">
            <Field label={tr("範囲", "Scope")} hint={tr("CLIの読込順は変わりません", "Doesn't change the CLI's load order")}>
              <select value={form.scopeKind} onChange={(e) => setForm({ ...form, scopeKind: e.target.value })}>
                <option value="personal">{tr("個人", "Personal")}</option>
                <option value="project">{tr("プロジェクト", "Project")}</option>
              </select>
            </Field>
            {form.scopeKind === "project" && (
              <Field label={tr("プロジェクト", "Project")}>
                <select value={form.scopeId ?? ""} onChange={(e) => setForm({ ...form, scopeId: e.target.value })}>
                  {projects.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.displayName}
                    </option>
                  ))}
                </select>
              </Field>
            )}
            <Field label={tr("タグ", "Tags")} hint={tr("カンマ区切り", "Comma-separated")}>
              <input value={form.tags} onChange={(e) => setForm({ ...form, tags: e.target.value })} />
            </Field>
            <Field label={tr("状態", "Status")} hint={tr("モデルの確信度ではありません", "Not the model's confidence")}>
              <select value={form.verificationStatus} onChange={(e) => setForm({ ...form, verificationStatus: e.target.value })}>
                {Object.entries(VERIFICATION).map(([k, v]) => (
                  <option key={k} value={k}>
                    {v}
                  </option>
                ))}
              </select>
            </Field>
            <Field label={tr("出典", "Source")} hint={tr("会話ID・ファイルなど", "Conversation ID, file, etc.")}>
              <input value={form.sourceReference} onChange={(e) => setForm({ ...form, sourceReference: e.target.value })} />
            </Field>
          </div>
          <div className="grid grid-2 grid-fields">
            <Toggle checked={!!form.autoApply} onChange={(v) => setForm({ ...form, autoApply: v })} label={tr("常に渡す", "Always pass")} hint={alwaysHint(form.scopeKind)} />
            <Field label={tr("渡し方", "How to pass")} hint={tr("全文は起動時の指示に入れます。必要なときだけは名前と説明だけを入れ、本文は AI が読むときに入ります（Claude Code。Codex は全文）", "Full text goes into the launch instructions. Only when needed adds just the name and description; the body enters when the AI reads it (Claude Code; Codex gets the full text)")}>
              <select value={form.delivery ?? "always"} onChange={(e) => setForm({ ...form, delivery: e.target.value })}>
                <option value="always">{tr("全文", "Full text")}</option>
                <option value="on_demand">{tr("必要なときだけ", "Only when needed")}</option>
              </select>
            </Field>
            {form.delivery === "on_demand" && (
              <Field label={tr("使う場面", "When to use")} hint={tr("AI はこれを見て本文を読むか決めます。空なら題名から作ります", "The AI decides from this whether to read the body. Built from the title if empty")}>
                <input value={form.useWhen ?? ""} maxLength={200} placeholder={tr("例：ログインまわりを変えるとき", "e.g. when changing login code")} onChange={(e) => setForm({ ...form, useWhen: e.target.value })} />
              </Field>
            )}
          </div>
          <Field label={tr("本文", "Body")} hint={tr("Markdown。APIキーなどの秘密は保存しないでください", "Markdown. Don't save secrets such as API keys")}>
            <textarea className="editor" rows={16} value={form.body} disabled={readOnly} onChange={(e) => setForm({ ...form, body: e.target.value })} />
          </Field>
          <div className="row">
            <Button variant="primary" onClick={save} disabled={!form.title.trim() || (readOnly && form.body !== d?.body) || (!!id && !dirty)}>
              {tr("保存", "Save")}
            </Button>
            {dirty && (
              <>
                <span className="small" style={{ color: "var(--amber)" }} title={tr("画面を移動しても残ります", "Kept when you switch screens")}>{tr("未保存", "Unsaved")}</span>
                <Button size="sm" variant="ghost" onClick={discard}>
                  {tr("破棄", "Discard")}
                </Button>
              </>
            )}
            <div className="spacer" />
            {id && (
              <Button
                size="sm"
                onClick={() => call("knowledge_archive", { id, expectedRevision: d.revision, archived: !d.archivedAt }).then(() => toast("success", d.archivedAt ? tr("アーカイブを解除しました", "Restored from the archive") : tr("アーカイブしました（原本は削除していません）", "Archived (the original isn't deleted)")))}
              >
                {d.archivedAt ? tr("戻す", "Restore") : d.sourceKind === "native_reference" ? tr("参照を解除", "Remove reference") : tr("アーカイブ", "Archive")}
              </Button>
            )}
          </div>
        </>
      )}
      {tab === "preview" && <MarkdownFile text={form.body} />}
      {tab === "history" && id && (
        <>
          <KV
            items={[
              [tr("場所", "Location"), <span className="mono small">{d.sourceDisplay}</span>],
              ["hash", <span className="mono small">{shortHash(d.fileHash)}</span>],
            ]}
          />
          <History id={id} currentHash={d.fileHash} readOnly={readOnly} />
        </>
      )}
      {tab === "deploy" && id && (
        <div>
          <div className="row" style={{ marginBottom: 8 }}>
            <span className="grow" />
            <Button size="sm" variant="primary" onClick={() => setDeploy(true)} disabled={d.body === null}>
              {tr("反映", "Apply")}
            </Button>
          </div>
          {(d.deployments ?? []).length === 0 ? (
            <div className="dim">{tr("なし", "None")}</div>
          ) : (
            <table className="tbl">
              <thead>
                <tr>
                  <th>CLI</th>
                  <th>{tr("反映先", "Applied to")}</th>
                  <th>{tr("版", "Revision")}</th>
                  <th><Hint text={tr("「配置済み」は読込の保証ではありません", "Deployed doesn't guarantee it was loaded")}>{tr("状態", "Status")}</Hint></th>
                  <th>{tr("更新", "Updated")}</th>
                </tr>
              </thead>
              <tbody>
                {d.deployments.map((x: any) => (
                  <tr key={x.id}>
                    <td>{ADAPTER[x.adapter]}</td>
                    <td className="mono small">{x.targetDisplay ?? (x.method === "session_paste" ? tr("貼付", "Pasted") : "—")}</td>
                    <td>r{x.artifactRevision}</td>
                    <td title={x.effectiveNote ?? ""}>
                      <Pill tone={x.state === "read_confirmed" ? "done" : x.state === "deployed" ? "teal" : "muted"}>{DEPLOY_STATE[x.effectiveState ?? x.state]}</Pill>
                    </td>
                    <td className="dim small">{fmtRelative(x.updatedAt)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}
      {conflict && (
        <ConflictModal
          conflict={conflict}
          mine={form.body}
          onClose={() => setConflict(null)}
          onReload={() => {
            // 本文は現在のファイルの内容にし、タイトル等の編集は残す
            const next = { ...form, body: conflict.current };
            putDraft(draftKey, { value: next, baseHash: conflict.currentHash, baseRevision: conflict.currentRevision, label: next.title.trim() || tr("新しい項目", "New item"), screen: "knowledge" });
            setConflict(null);
          }}
          onSave={async (text: string) => {
            try {
              const r = await call<any>("knowledge_save", { request: payload(conflict.currentHash, text) });
              afterSave(r, { ...form, body: text });
              setConflict(null);
              toast("success", tr("保存しました", "Saved"));
            } catch (e) {
              toast("error", errorMessage(e));
            }
          }}
        />
      )}
      {deploy && id && <DeployModal ids={[id]} projects={projects} defaultProject={d.scopeKind === "project" ? d.scopeId : null} onClose={() => setDeploy(false)} />}
    </Card>
  );
}

function ConflictModal({ conflict, mine, onClose, onReload, onSave }: { conflict: any; mine: string; onClose: () => void; onReload: () => void; onSave: (t: string) => void }) {
  const [merged, setMerged] = useState(mine);
  return (
    <Modal
      wide
      title={tr("競合（未保存）", "Conflict (not saved)")}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("編集に戻る", "Back to editing")}</Button>
          <Button onClick={onReload} title={tr("編集した本文は消えます", "Your edited text will be lost")}>{tr("現在の内容にする", "Use current content")}</Button>
          <Button variant="primary" onClick={() => onSave(merged)}>
            {tr("保存", "Save")}
          </Button>
        </>
      }
    >
      <div className="three-way">
        <Field label={tr("編集前", "Before your edits")}>
          <textarea readOnly value={conflict.base} />
        </Field>
        <Field label={tr(`現在（r${conflict.currentRevision}）`, `Current (r${conflict.currentRevision})`)}>
          <textarea readOnly value={conflict.current} />
        </Field>
        <Field label={tr("保存する内容", "Content to save")}>
          <textarea value={merged} onChange={(e) => setMerged(e.target.value)} />
        </Field>
      </div>
      <h3 style={{ margin: "8px 0" }}>{tr("編集前 → 現在", "Before your edits → current")}</h3>
      <LineDiffView diff={conflict.baseToCurrent} />
    </Modal>
  );
}

function History({ id, currentHash, readOnly }: { id: string; currentHash: string; readOnly: boolean }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery(["knowledge"], () => call<any[]>("knowledge_history", { id }), [id]);
  const [view, setView] = useState<any>(null);
  return (
    <div>
      {(q.data ?? []).map((r) => (
        <div key={r.revision} className="row small" style={{ padding: "4px 0", borderBottom: "1px solid var(--border-soft)" }}>
          <Pill>r{r.revision}</Pill>
          <span className="grow">{r.note ?? ""}</span>
          <span className="mono dim">{shortHash(r.contentHash)}</span>
          <span className="dim">{fmtTime(r.createdAt)}</span>
          <Button size="sm" icon="eye" onClick={() => call("knowledge_revision", { id, revision: r.revision }).then(setView)}>
            {tr("表示", "View")}
          </Button>
          {!readOnly && r.contentHash !== currentHash && (
            <Button size="sm" onClick={() => call("knowledge_restore", { id, revision: r.revision, expectedHash: currentHash }).then(() => toast("success", tr(`r${r.revision}の内容を新しい版として保存しました`, `Saved r${r.revision} as a new revision`))).catch((e) => toast("error", errorMessage(e)))}>
              {tr("戻す", "Restore")}
            </Button>
          )}
        </div>
      ))}
      {view && (
        <Modal title={`r${view.revision}: ${view.title}`} onClose={() => setView(null)}>
          <MarkdownFile text={view.body} />
        </Modal>
      )}
    </div>
  );
}

export function DeployModal({ ids, projects, defaultProject, onClose }: { ids: string[]; projects: any[]; defaultProject: string | null; onClose: () => void }) {
  const toast = useUi((s) => s.toast);
  const [adapter, setAdapter] = useState("claude_code");
  const [target, setTarget] = useState(defaultProject ? "project" : "personal");
  const [projectId, setProjectId] = useState(defaultProject ?? projects[0]?.id ?? "");
  const [remove, setRemove] = useState(false);
  const [plan, setPlan] = useState<any>(null);
  const [err, setErr] = useState<unknown>(null);
  const preview = async () => {
    setErr(null);
    try {
      setPlan(await call("deployment_plan", { request: { artifactIds: ids, adapter, target, projectId: target === "project" ? projectId : null, remove } }));
    } catch (e) {
      setErr(e);
    }
  };
  return (
    <Modal
      wide
      title={tr("CLIへ反映", "Apply to CLI")}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          {!plan ? (
            <Button variant="primary" onClick={preview}>
              {tr("確認", "Review")}
            </Button>
          ) : (
            <Button
              variant="primary"
              onClick={async () => {
                try {
                  await call("deployment_apply", { planId: plan.planId });
                  toast("success", remove ? tr("反映先からブロックを取り除きました", "Removed the block from the target") : tr("反映しました（新しいセッションから読み込まれます）", "Applied (loaded by new sessions)"));
                  onClose();
                } catch (e) {
                  setErr(e);
                  setPlan(null);
                }
              }}
            >
              {remove ? tr("取り除く", "Remove") : tr("反映", "Apply")}
            </Button>
          )}
        </>
      }
    >
      <ErrorBox error={err} />
      <div className="grid grid-3">
        <Field label="CLI">
          <select value={adapter} onChange={(e) => { setAdapter(e.target.value); setPlan(null); }}>
            <option value="claude_code">{tr("Claude Code（CLAUDE.md）", "Claude Code (CLAUDE.md)")}</option>
            <option value="codex">{tr("Codex（AGENTS.md）", "Codex (AGENTS.md)")}</option>
          </select>
        </Field>
        <Field label={tr("反映先", "Apply to")}>
          <select value={target} onChange={(e) => { setTarget(e.target.value); setPlan(null); }}>
            <option value="project">{tr("プロジェクト", "Project")}</option>
            <option value="personal">{tr("個人", "Personal")}</option>
          </select>
        </Field>
        {target === "project" && (
          <Field label={tr("プロジェクト", "Project")}>
            <select value={projectId} onChange={(e) => { setProjectId(e.target.value); setPlan(null); }}>
              {projects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.displayName}
                </option>
              ))}
            </select>
          </Field>
        )}
      </div>
      <label className="toggle small">
        <input type="checkbox" checked={remove} onChange={(e) => { setRemove(e.target.checked); setPlan(null); }} /> {tr("取り除く", "Remove")}
      </label>
      {plan && (
        <div style={{ marginTop: 10 }}>
          <KV items={[[tr("反映先", "Target"), <span className="mono">{plan.targetDisplay}</span>], [tr("既存ファイル", "Existing file"), plan.exists ? tr(`あり（${shortHash(plan.expectedHash)}）`, `Exists (${shortHash(plan.expectedHash)})`) : tr("新規", "New")], [tr("反映", "Takes effect"), plan.timing]]} />
          {plan.notes.map((n: string) => (
            <div key={n} className="dim small">
              {tr(<>・{n}</>, <>• {n}</>)}
            </div>
          ))}
          <h3 style={{ margin: "8px 0" }}>{tr("差分", "Diff")}</h3>
          <LineDiffView diff={plan.diff} />
        </div>
      )}
    </Modal>
  );
}

function NativeRegister({ projects, onClose, onDone }: { projects: any[]; onClose: () => void; onDone: (id: string) => void }) {
  const toast = useUi((s) => s.toast);
  const [projectId, setProjectId] = useState(projects[0]?.id ?? "");
  const locs = useQuery(["knowledge"], () => call<any[]>("knowledge_native_locations", { projectId: projectId || null }), [projectId]);
  return (
    <Modal wide title={tr("登録", "Register")} onClose={onClose}>
      <Field label={tr("プロジェクト", "Project")}>
        <select value={projectId} onChange={(e) => setProjectId(e.target.value)}>
          <option value="">{tr("個人", "Personal")}</option>
          {projects.map((p) => (
            <option key={p.id} value={p.id}>
              {p.displayName}
            </option>
          ))}
        </select>
      </Field>
      {locs.loading && <Loading />}
      <table className="tbl">
        <tbody>
          {(locs.data ?? []).map((l) => (
            <tr key={l.path}>
              <td>{ADAPTER[l.adapter]}</td>
              <td>
                <Pill tone={l.kind === "native_auto_memory" ? "muted" : "info"}>{KNOWLEDGE_KIND[l.kind]}</Pill>
              </td>
              <td className="mono small" title={l.note}>
                {l.displayPath}

              </td>
              <td>
                {!l.exists ? (
                  <span className="dim small">—</span>
                ) : l.registeredId ? (
                  <Button size="sm" onClick={() => onDone(l.registeredId)}>
                    {tr("開く", "Open")}
                  </Button>
                ) : (
                  <Button size="sm" onClick={() => call<any>("knowledge_register_location", { projectId: projectId || null, path: l.path }).then((r) => onDone(r.id)).catch((e) => toast("error", errorMessage(e)))}>
                    {tr("登録", "Register")}
                  </Button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="row" style={{ marginTop: 10 }}>
        <Button
          icon="file"
          onClick={() =>
            call<any>("knowledge_register_native", { request: { kind: "rule", scopeKind: projectId ? "project" : "personal", scopeId: projectId || null } })
              .then((r) => r && !r.cancelled && onDone(r.id))
              .catch((e) => toast("error", errorMessage(e)))
          }
        >
          {tr("ファイルを選ぶ", "Choose file")}
        </Button>
      </div>
    </Modal>
  );
}

function PackModal({ items, onClose, toast }: { items: any[]; onClose: () => void; toast: (k: any, t: string) => void }) {
  const [ids, setIds] = useState<string[]>([]);
  const [pack, setPack] = useState<any>(null);
  const [runId, setRunId] = useState("");
  const runs = useQuery(["runs"], () => call<any[]>("session_list", { filter: { liveOnly: true } }), []);
  return (
    <Modal wide title={tr("パック", "Pack")} onClose={onClose}>
      <div className="listing" style={{ maxHeight: 200, overflow: "auto" }}>
        {items.filter((i) => !i.archivedAt).map((i) => (
          <label key={i.id} className="toggle small">
            <input type="checkbox" checked={ids.includes(i.id)} onChange={(e) => setIds(e.target.checked ? [...ids, i.id] : ids.filter((x) => x !== i.id))} />
            {i.title} <span className="dim">{KNOWLEDGE_KIND[i.kind]}</span>
          </label>
        ))}
      </div>
      <div className="row" style={{ margin: "10px 0" }}>
        <Button disabled={ids.length === 0} onClick={() => call("context_pack", { ids }).then(setPack, toastError)}>
          {tr("作成", "Create")}
        </Button>
        {pack && (
          <Button onClick={() => navigator.clipboard.writeText(pack.markdown).then(() => toast("success", tr("コピーしました", "Copied")))}>
            {tr("コピー", "Copy")}
          </Button>
        )}
      </div>
      {pack && (
        <>
          <textarea readOnly rows={10} value={pack.markdown} />
          <div className="row" style={{ marginTop: 8 }}>
            <select value={runId} onChange={(e) => setRunId(e.target.value)} style={{ maxWidth: 360 }}>
              <option value="">{tr("セッション", "Session")}</option>
              {(runs.data ?? []).map((r) => (
                <option key={r.runId} value={r.runId}>
                  {tr(<>{r.taskTitle}（{ADAPTER[r.adapter]}）</>, <>{r.taskTitle} ({ADAPTER[r.adapter]})</>)}
                </option>
              ))}
            </select>
            <Button disabled={!runId} title={tr("Enterは送りません", "Doesn't press Enter")} onClick={() => call<any>("context_pack_send", { runId, ids }).then((r) => toast("success", r.note)).catch((e) => toast("error", errorMessage(e)))}>
              {tr("貼り付け", "Paste")}
            </Button>
          </div>
        </>
      )}
    </Modal>
  );
}
