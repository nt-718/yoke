// ツール（AIが使うスクリプト・OpenAPI。DEC-20261202-tools-and-library）：一覧・設定・エンドポイント・中身。
// 元の場所のファイルを参照するだけで、写し・編集・実行はしない。登録する場所はネイティブの選択から受け取る。
import { labels, tr } from "../../../shared/i18n";
import { useEffect, useState, type ReactNode } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { useQuery } from "../../../shared/api/useQuery";
import { useUi } from "../../../app/navigation/store";
import { askDiscard } from "../../../shared/confirm";
import { sameFields, useDrafts, useViewState } from "../../../shared/drafts";
import { Button, Card, Empty, ErrorBox, Field, KV, Loading, Pill, Tabs } from "../../../shared/ui";
import { PageHead } from "../../../app/window/PageHead";
import { fmtRelative } from "../../../shared/format";
import { fmtBytes } from "../../viewer/model";

const KIND: Record<string, string> = labels(() => ({ script: tr("スクリプト", "Script"), openapi: "OpenAPI", other: tr("ファイル", "File") }));

type TForm = { name: string; purpose: string; usage: string };
type TTab = "settings" | "endpoints" | "content";

export function Tools({ head }: { head: ReactNode }) {
  const toast = useUi((s) => s.toast);
  // 検索・選択中のツールは画面を離れても保持する
  const [q, setQ] = useViewState("tools.q", "");
  const [kind, setKind] = useViewState("tools.kind", "");
  const [archived, setArchived] = useViewState("tools.archived", false);
  const [sel, setSel] = useViewState<string | null>("tools.sel", null);
  const drafts = useDrafts((s) => s.drafts);
  const list = useQuery(["tools", "profiles"], () => call<any[]>("tool_list", { filter: { q: q || null, kind: kind || null, includeArchived: archived } }), [q, kind, archived]);
  const register = () =>
    call<any>("tool_register_dialog")
      .then((r) => {
        if (r.cancelled) return;
        setSel(r.id);
        if (!r.created) toast("info", tr("登録済みです", "Already registered"));
      })
      .catch((e) => toast("error", errorMessage(e)));
  return (
    <div className="content content-three">
      <PageHead>
        {head}
        <Button variant="primary" icon="plus" title={tr("ファイルを参照します（コピー・実行しません）", "References a file (doesn't copy or run it)")} onClick={register}>
          {tr("登録", "Register")}
        </Button>
      </PageHead>
      <div className="three">
        <div>
          <div className="filter-group">
            <h4>{tr("種類", "Type")}</h4>
            {[["", tr("すべて", "All")], ...Object.entries(KIND)].map(([k, v]) => (
              <button key={k} className={`filter-btn ${kind === k ? "on" : ""}`} onClick={() => setKind(k)}>
                {v}
              </button>
            ))}
          </div>
          <label className="toggle small">
            <input type="checkbox" checked={archived} onChange={(e) => setArchived(e.target.checked)} /> {tr("アーカイブ済み", "Archived")}
          </label>
        </div>
        <div>
          <input type="search" placeholder={tr("検索", "Search")} value={q} onChange={(e) => setQ(e.target.value)} style={{ marginBottom: 8 }} />
          <ErrorBox error={list.error} onRetry={list.reload} />
          {list.data && list.data.length === 0 && <Empty title={tr("なし", "None")} />}
          <div className="listing">
            {(list.data ?? []).map((t) => (
              <div key={t.id} className={`list-item ${sel === t.id ? "on" : ""}`} onClick={() => setSel(t.id)}>
                <div className="row">
                  <b className="ellipsis grow">{t.name}</b>
                  {drafts[`tool:${t.id}`] && <Pill tone="amber">{tr("未保存", "Unsaved")}</Pill>}
                  <span className="dim small nowrap">{fmtRelative(t.updatedAt)}</span>
                </div>
                <div className="dim small ellipsis">{t.purpose || "—"}</div>
                <div className="row row-wrap small" style={{ marginTop: 3 }}>
                  <Pill tone="info">{KIND[t.kind]}</Pill>
                  <FileState t={t} />
                  {t.api && <span className="dim">{apiLabel(t)}</span>}
                  {t.agentCount > 0 && <Pill tone="teal">{tr(<>エージェント {t.agentCount}</>, <>Agents {t.agentCount}</>)}</Pill>}
                  {t.archivedAt && <Pill>{tr("アーカイブ済み", "Archived")}</Pill>}
                </div>
              </div>
            ))}
          </div>
        </div>
        <div>{sel ? <ToolDetail key={sel} id={sel} /> : <Empty title={tr("未選択", "Nothing selected")} />}</div>
      </div>
    </div>
  );
}

/** 一覧に添えるAPIの名前（ツール名と同じなら省く）とエンドポイントの数 */
function apiLabel(t: any): string {
  return [t.api.title !== t.name && t.api.title, tr(`エンドポイント ${t.api.endpointCount}`, `Endpoints ${t.api.endpointCount}`)].filter(Boolean).join(tr("・", " · "));
}

function FileState({ t }: { t: any }) {
  if (!t.fileExists) return <Pill tone="amber" title={tr("起動時に渡しません", "Not passed at launch")}>{tr("ファイルなし", "File missing")}</Pill>;
  if (t.apiError) return <Pill tone="amber" title={t.apiError}>{tr("読めません", "Can't read")}</Pill>;
  return null;
}

function ToolDetail({ id }: { id: string }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery(["tools", "profiles"], () => call<any>("tool_get", { id }), [id]);
  const [tab, setTab] = useViewState<TTab>(`tools.tab.${id}`, "settings");
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Loading />;
  const t = q.data;
  const shown: TTab = tab === "endpoints" && !t.api ? "settings" : tab;
  return (
    <Card title={t.name} actions={<><Pill>r{t.revision}</Pill><Pill tone="info">{KIND[t.kind]}</Pill></>}>
      <Tabs<TTab>
        value={shown}
        onChange={setTab}
        tabs={[
          { id: "settings", label: tr("設定", "Settings") },
          ...(t.api ? [{ id: "endpoints" as const, label: tr(`エンドポイント ${t.api.endpointCount}`, `Endpoints ${t.api.endpointCount}`) }] : []),
          { id: "content", label: tr("中身", "Contents") },
        ]}
      />
      {shown === "settings" && <ToolSettings t={t} toast={toast} />}
      {shown === "endpoints" && <Endpoints api={t.api} />}
      {shown === "content" && <Content t={t} />}
    </Card>
  );
}

function ToolSettings({ t, toast }: { t: any; toast: ReturnType<typeof useUi.getState>["toast"] }) {
  const navigate = useUi((s) => s.navigate);
  // 編集内容は画面を移動しても残す（保存・破棄するまで）
  const draftKey = `tool:${t.id}`;
  const draft = useDrafts((s) => s.drafts[draftKey]);
  const putDraft = useDrafts((s) => s.put);
  const dropDraft = useDrafts((s) => s.drop);
  const loaded: TForm = { name: t.name, purpose: t.purpose, usage: t.usage };
  const form: TForm = (draft?.value as TForm | undefined) ?? loaded;
  const stale = !!draft && draft.baseRevision !== t.revision;
  const dirty = !!draft && !sameFields(draft.value, loaded);
  useEffect(() => {
    if (draft && !stale && sameFields(draft.value, loaded)) dropDraft(draftKey);
  });
  const set = (patch: Partial<TForm>) => {
    const next = { ...form, ...patch };
    if (sameFields(next, loaded) && !stale) return dropDraft(draftKey);
    putDraft(draftKey, { value: next, baseRevision: draft ? draft.baseRevision : t.revision, baseHash: null, label: next.name.trim() || t.name, screen: "tools" });
  };
  const save = async () => {
    const saving = form;
    try {
      const r = await call<any>("tool_save", { id: t.id, patch: saving, expectedRevision: draft?.baseRevision ?? t.revision });
      // 保存を待つ間に追加で編集した内容は残し、次の保存の基準だけ更新する
      const cur = useDrafts.getState().drafts[draftKey];
      if (!cur || sameFields(cur.value, saving)) dropDraft(draftKey);
      else putDraft(draftKey, { ...cur, baseRevision: r.revision });
      toast("success", tr("保存しました（起動済みのセッションには影響しません）", "Saved (sessions already running aren't affected)"));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const relink = async () => {
    try {
      const r = await call<any>("tool_relink_dialog", { id: t.id, expectedRevision: t.revision });
      if (r.cancelled) return;
      // 場所だけの変更なので、書きかけの文はそのまま保存できるようにする
      const cur = useDrafts.getState().drafts[draftKey];
      if (cur && cur.baseRevision === t.revision) putDraft(draftKey, { ...cur, baseRevision: r.revision });
      toast("success", tr("ファイルを変えました", "Changed the file"));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const archive = () =>
    call("tool_archive", { id: t.id, expectedRevision: t.revision, archived: !t.archivedAt })
      .then(() => toast("success", t.archivedAt ? tr("アーカイブを解除しました", "Restored from the archive") : tr("アーカイブしました（ファイルは削除していません）", "Archived (the file isn't deleted)")))
      .catch((e) => toast("error", errorMessage(e)));
  return (
    <>
      {stale && (
        <div className="notice notice-amber small" style={{ marginBottom: 8 }}>
          {tr(<>別の場所で更新（r{draft?.baseRevision} → r{t.revision}）</>, <>Updated elsewhere (r{draft?.baseRevision} → r{t.revision})</>)}
        </div>
      )}
      <Field label={tr("名前", "Name")}>
        <input value={form.name} onChange={(e) => set({ name: e.target.value })} />
      </Field>
      <Field label={tr("用途", "Purpose")} hint={tr("いつ使うか。起動時にAIへ渡します", "When to use it. Passed to the AI at launch")}>
        <textarea rows={2} value={form.purpose} onChange={(e) => set({ purpose: e.target.value })} />
      </Field>
      <Field label={tr("呼び方", "Usage")} hint={tr("コマンドや接続の仕方。APIキーなどの秘密は書かず、環境変数の名前にしてください", "The command or how to connect. Don't write secrets such as API keys; use environment variable names")}>
        <textarea className="mono" rows={3} value={form.usage} placeholder={t.kind === "openapi" ? "curl -H \"Authorization: Bearer $API_TOKEN\" …" : "python3 deploy.py --env dev"} onChange={(e) => set({ usage: e.target.value })} />
      </Field>
      <div className="row">
        <Button variant="primary" onClick={save} disabled={!form.name.trim() || !dirty}>
          {tr("保存", "Save")}
        </Button>
        {dirty && (
          <>
            <span className="small" style={{ color: "var(--amber)" }} title={tr("画面を移動しても残ります", "Kept when you switch screens")}>{tr("未保存", "Unsaved")}</span>
            <Button size="sm" variant="ghost" onClick={async () => { if (await askDiscard(t.name)) dropDraft(draftKey); }}>
              {tr("破棄", "Discard")}
            </Button>
          </>
        )}
        <div className="spacer" />
        <Button size="sm" onClick={archive}>
          {t.archivedAt ? tr("戻す", "Restore") : tr("アーカイブ", "Archive")}
        </Button>
      </div>
      <div style={{ marginTop: 14 }}>
        <KV
          items={[
            [
              tr("ファイル", "File"),
              <span className="row row-wrap">
                <span className="mono small">{t.sourceDisplay}</span> <FileState t={t} />
                <Button size="sm" onClick={relink}>
                  {tr("変更", "Change")}
                </Button>
              </span>,
            ],
            ...(t.api
              ? ([
                  ["API", [t.api.title, t.api.version].filter(Boolean).join(" ") || "—"],
                  [tr("接続先", "Servers"), t.api.servers.length ? <span className="mono small">{t.api.servers.join(" ")}</span> : "—"],
                ] as [ReactNode, ReactNode][])
              : []),
            [
              tr("エージェント", "Agents"),
              t.agents.length ? (
                <span className="row row-wrap">
                  {t.agents.map((a: any) => (
                    <Button
                      key={a.id}
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        useDrafts.getState().setView("profiles.sel", a.id);
                        navigate({ screen: "profiles" });
                      }}
                    >
                      {a.name}
                    </Button>
                  ))}
                </span>
              ) : (
                <span className="dim">{tr("なし", "None")}</span>
              ),
            ],
          ]}
        />
      </div>
    </>
  );
}

function Endpoints({ api }: { api: any }) {
  const [q, setQ] = useState("");
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const rows = api.endpoints.filter((e: any) => words.every((w) => `${e.method} ${e.path} ${e.summary ?? ""}`.toLowerCase().includes(w)));
  return (
    <>
      <div className="row" style={{ marginBottom: 8 }}>
        <input type="search" placeholder={tr("検索", "Search")} value={q} onChange={(e) => setQ(e.target.value)} />
        {api.endpoints.length < api.endpointCount && (
          <span className="dim small nowrap">
            {api.endpoints.length} / {api.endpointCount}
          </span>
        )}
      </div>
      {rows.length === 0 ? (
        <div className="dim">{tr("なし", "None")}</div>
      ) : (
        <table className="tbl">
          <tbody>
            {rows.map((e: any) => (
              <tr key={`${e.method} ${e.path}`}>
                <td className="mono small nowrap">{e.method}</td>
                <td className="mono small" style={{ overflowWrap: "anywhere" }}>{e.path}</td>
                <td className="small">{e.summary ?? ""}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}

function Content({ t }: { t: any }) {
  const q = useQuery(["tools"], () => call<any>("tool_read", { id: t.id }), [t.id, t.revision]);
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Loading />;
  return (
    <>
      <div className="dim small" style={{ marginBottom: 6 }}>
        {fmtBytes(q.data.size)} {q.data.truncated && <Pill>{tr("途中まで", "Truncated")}</Pill>}
      </div>
      {q.data.binary ? <div className="dim">{tr("バイナリ", "Binary")}</div> : <pre className="tool-content">{q.data.text}</pre>}
    </>
  );
}
