// S06 スキル：一覧・詳細（概要（利用状態・配置先）/編集/プレビュー/補助ファイル/履歴/互換性/利用履歴）。構造チェックは実行しない。
import { labels, tr } from "../../../shared/i18n";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { useQuery } from "../../../shared/api/useQuery";
import { useUi } from "../../../app/navigation/store";
import { askDiscard } from "../../../shared/confirm";
import { useDrafts, useViewState } from "../../../shared/drafts";
import { AVAIL_TONE, availSummary } from "./availability";
import { Button, Card, Empty, ErrorBox, Field, Hint, KV, LineDiffView, Loading, MarkdownFile, Modal, Pill, Tabs } from "../../../shared/ui";
import { LibraryActions } from "../LibraryActions";
import { SkillRefPicker } from "./SkillRefPicker";
import { LibrarySelect } from "../LibrarySelect";
import { PageHead } from "../../../app/window/PageHead";
import { ADAPTER, DEPLOY_STATE, fmtRelative, fmtTime, shortHash } from "../../../shared/format";
import { fileKindOf } from "../../viewer/model";

// 種類の名前は「原本がどこにあるか」で呼ぶ（DEC-20261128-skill-kind-names）。内部の値（managed/native_reference/vendor）は変えない
const SRC: Record<string, string> = labels(() => ({ managed: "yoke", native_reference: tr("フォルダ", "Folder"), vendor: tr("外部", "External") }));
const SRC_HINT: Record<string, string> = labels(() => ({
  managed: tr("原本はyokeの中にあります。保存するたびに版が残ります", "The original lives in yoke. A revision is kept each time you save"),
  native_reference: tr("登録したフォルダのファイルをそのまま参照します（コピーしません）。編集すると原本が変わります", "References the files in the registered folder as they are (no copy). Editing changes the originals"),
  vendor: tr("claude.aiとの同期や管理者の配布で管理されています。変えるには複製してください", "Managed by claude.ai sync or an administrator. Duplicate it to make changes"),
}));

export function Skills({ head }: { head: ReactNode }) {
  const toast = useUi((s) => s.toast);
  // 検索・選択中のスキルは画面を離れても保持する
  const [q, setQ] = useViewState("skills.q", "");
  const [kind, setKind] = useViewState("skills.kind", "");
  const [archived, setArchived] = useViewState("skills.archived", false);
  const [sel, setSel] = useViewState<string | null>("skills.sel", null);
  const drafts = useDrafts((s) => s.drafts);
  const [srcOpen, setSrcOpen] = useState(false);
  const [creating, setCreating] = useState(false);
  const sources = useQuery(["skills"], () => call<any[]>("skill_source_list"), []);
  const list = useQuery(["skills"], () => call<any[]>("skill_list", { filter: { q: q || null, sourceKind: kind || null, includeArchived: archived } }), [q, kind, archived]);
  useEffect(() => {
    call("skill_scan").catch(() => {});
  }, []);
  return (
    <div className="content content-three">
      <PageHead>
        {head}
        <label className="toggle small">
          <input type="checkbox" checked={archived} onChange={(e) => setArchived(e.target.checked)} /> {tr("アーカイブ済み", "Archived")}
        </label>
        <Button icon="refresh" onClick={() => call("skill_scan").then(() => toast("success", tr("再読み込みしました", "Reloaded"))).catch((e) => toast("error", errorMessage(e)))}>
          {tr("再読み込み", "Reload")}
        </Button>
        <Button
          title={tr("yoke-cli の使い方（コマンド・JSONの形・承認を代行しないこと）を書いたスキル。追加後に配置先を選んで CLI へ配置します", "A skill describing how to use yoke-cli (commands, JSON format, and not approving on your behalf). After adding it, choose where to deploy it")}
          onClick={() =>
            call<{ id: string; created: boolean }>("skill_install_bundled")
              .then((r) => {
                setSel(r.id);
                toast("success", r.created ? tr("yoke-cli のスキルを追加しました。配置先を選んでください", "Added the yoke-cli skill. Choose where to deploy it") : tr("yoke-cli のスキルは追加済みです", "The yoke-cli skill is already added"));
              })
              .catch((e) => toast("error", errorMessage(e)))
          }
        >
          {tr("yoke-cli を追加", "Add yoke-cli")}
        </Button>
        <LibraryActions registerTitle={tr("SKILL.md のあるフォルダを参照します（移動・変更しません）", "References a folder containing SKILL.md (doesn't move or change it)")} onRegister={() => setSrcOpen(true)} onCreate={() => setCreating(true)} />
      </PageHead>
      <div className="three">
        <div>
          <input type="search" placeholder={tr("検索", "Search")} value={q} onChange={(e) => setQ(e.target.value)} style={{ marginBottom: 8 }} />
          <div className="lib-filters">
            <LibrarySelect label={tr("種類", "Type")} value={kind} onChange={setKind} title={kind ? SRC_HINT[kind] : Object.entries(SRC).map(([k, v]) => tr(`${v}：${SRC_HINT[k]}`, `${v}: ${SRC_HINT[k]}`)).join("\n")} options={[["", tr("すべて", "All")], ...Object.entries(SRC)]} />
          </div>
          <ErrorBox error={list.error} onRetry={list.reload} />
          {list.data && list.data.length === 0 && <Empty title={tr("なし", "None")} />}
          <div className="listing">
            {(list.data ?? []).map((s) => (
              <div key={s.id} className={`list-item ${sel === s.id ? "on" : ""}`} onClick={() => setSel(s.id)}>
                <div className="row">
                  <b className="ellipsis grow">{s.name}</b>
                  {drafts[`skill:${s.id}`] && <Pill tone="amber" title={tr("SKILL.mdに未保存の編集があります", "SKILL.md has unsaved changes")}>{tr("未保存", "Unsaved")}</Pill>}
                  <Pill tone={s.sourceKind === "managed" ? "teal" : s.sourceKind === "vendor" ? "muted" : "info"}>{SRC[s.sourceKind]}</Pill>
                </div>
                <div className="dim small ellipsis">{s.description || "—"}</div>
                <div className="row row-wrap small" style={{ marginTop: 3 }}>
                  {s.errorCount > 0 && <Pill tone="red">{tr(<>エラー {s.errorCount}</>, <>Errors {s.errorCount}</>)}</Pill>}
                  {s.warningCount > 0 && <Pill tone="amber">{tr(<>警告 {s.warningCount}</>, <>Warnings {s.warningCount}</>)}</Pill>}
                  {s.nameCollisions > 0 && <Pill tone="amber">{tr(<>同名 {s.nameCollisions + 1}件</>, <>Same name {s.nameCollisions + 1}</>)}</Pill>}
                  {(() => {
                    const a = availSummary(s.availability);
                    return a && <Pill tone={AVAIL_TONE[a.state]} title={tr(`CLIでの利用状態\n${a.title}`, `Availability in CLIs\n${a.title}`)}>{a.label}</Pill>;
                  })()}
                  {s.invocations > 0 && <Pill>{tr(<>呼出 {s.invocations}</>, <>Calls {s.invocations}</>)}</Pill>}
                  {s.archivedAt ? (
                    <Pill>{s.externalChange === "missing" ? tr("原本なし", "Original missing") : tr("アーカイブ済み", "Archived")}</Pill>
                  ) : (
                    s.externalChange && <Pill tone="amber">{tr("外部で変更", "Changed externally")}</Pill>
                  )}
                  <span className="dim">{s.sourceLabel ?? ""}</span>
                </div>
              </div>
            ))}
          </div>
          <details className="advanced">
            <summary>{tr("フォルダ", "Folder")}</summary>
            {(sources.data ?? []).length === 0 && <div className="dim small">{tr("なし", "None")}</div>}
            {(sources.data ?? []).map((s) => (
              <div key={s.id} className="small" style={{ padding: "3px 0" }} title={s.displayPath}>
                <div className="ellipsis">{s.label}</div>
                <div className="dim mono ellipsis">{s.displayPath}</div>
                {/* 登録の解除は画面に置かない（押すとそのフォルダのスキルが一覧からまとめて消え、紛らわしいため。DEC-20261128-no-unregister-folder-button）。
                    解除は yoke-cli skill source remove で行う */}
                <div className="dim">{s.skillCount}</div>
              </div>
            ))}
          </details>
        </div>
        <div>{sel ? <SkillDetail key={sel} id={sel} onSelect={setSel} /> : (list.data ?? []).length > 0 ? <Empty title={tr("未選択", "Nothing selected")} /> : null}</div>
      </div>
      {srcOpen && <SourceModal onClose={() => setSrcOpen(false)} />}
      {creating && <CreateSkill onClose={() => setCreating(false)} onCreated={(id) => { setCreating(false); setSel(id); }} />}
    </div>
  );
}

function SkillDetail({ id, onSelect }: { id: string; onSelect: (id: string) => void }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery(["skills"], () => call<any>("skill_get", { id }), [id]);
  const [savedTab, setTab] = useViewState<"overview" | "body" | "preview" | "files" | "history" | "compat" | "usage" | "deploy">(`skills.tab.${id}`, "overview");
  // 「配置」タブは外し、概要の利用状態の行から操作する（DEC-20261206-remove-skill-placement-tab）。前に選んでいた場合は概要を開く
  const tab = savedTab === "deploy" ? "overview" : savedTab;
  // SKILL.mdの編集内容は画面を移動しても残す（保存・破棄するまで）
  const draftKey = `skill:${id}`;
  const draft = useDrafts((st) => st.drafts[draftKey]);
  const putDraft = useDrafts((st) => st.put);
  const dropDraft = useDrafts((st) => st.drop);
  const mdRef = useRef<HTMLTextAreaElement>(null);
  const [file, setFile] = useState<any>(null);
  const [deploy, setDeploy] = useState<string | null>(null);
  const [toggle, setToggle] = useState<{ adapter: string; enabled: boolean } | null>(null);
  useEffect(() => {
    // 再読込で原本と同じ内容になった下書きは残さない
    if (draft && q.data && draft.baseHash === q.data.skillMdHash && draft.value === (q.data.skillMd ?? "")) dropDraft(draftKey);
  });
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Loading />;
  const s = q.data;
  const md: string = draft ? draft.value : (s.skillMd ?? "");
  const mdDirty = !!draft && draft.value !== (s.skillMd ?? "");
  const mdStale = !!draft && draft.baseHash !== s.skillMdHash;
  const setMd = (v: string) => {
    if (v === (s.skillMd ?? "") && !mdStale) return dropDraft(draftKey);
    putDraft(draftKey, { value: v, baseHash: draft ? draft.baseHash : s.skillMdHash, baseRevision: draft ? draft.baseRevision : s.revision, label: tr(`${s.name}（SKILL.md）`, `${s.name} (SKILL.md)`), screen: "skills" });
  };
  const editable = !s.readOnly && s.sourceKind !== "vendor";
  const diags = s.check?.diagnostics ?? [];
  // 一覧から外す・戻す（DEC-20261208-archive-skills）。ファイルは消さない。元に戻せるので確認は出さない（DEC-20261130-confirm-destructive-actions）
  const archived = !!s.archivedAt;
  // CLIのスキルのフォルダにある原本は、yokeで外してもCLIが読み込み続ける
  const cliReadsOriginal = s.sourceKind !== "managed" && Object.values(s.availability ?? {}).some((a: any) => ["deployed", "read_confirmed"].includes(a?.state));
  const archive = () =>
    call("skill_archive", { id, archived: !archived })
      .then(() =>
        toast(
          "success",
          archived
            ? tr("アーカイブを解除しました", "Restored from the archive")
            : cliReadsOriginal
              ? tr("アーカイブしました（ファイルは削除していません）。原本はCLIのスキルのフォルダにあるため、CLIからは引き続き読み込まれます。止めるには先に「無効化」してください", "Archived (the files aren't deleted). The original is in a CLI's skill folder, so the CLI still loads it. To stop that, Disable it first")
              : tr("アーカイブしました（ファイルは削除していません）。エージェントにも渡りません", "Archived (the files aren't deleted). It's no longer passed to agents"),
        ),
      )
      .catch((e) => toast("error", errorMessage(e)));
  return (
    <div className="col">
      <Tabs
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "overview", label: tr("概要", "Overview") },
          { id: "body", label: tr("編集", "Edit") },
          { id: "preview", label: tr("プレビュー", "Preview") },
          { id: "files", label: tr("ファイル", "Files") },
          { id: "history", label: tr("履歴", "History") },
          { id: "compat", label: tr(`互換性${diags.some((d: any) => d.severity === "error") ? " ⚠" : ""}`, `Compatibility${diags.some((d: any) => d.severity === "error") ? " ⚠" : ""}`) },
          { id: "usage", label: tr("呼出", "Calls") },
        ]}
      />
      <Card title={s.name} actions={<><Pill>r{s.revision}</Pill><Pill tone={s.sourceKind === "managed" ? "teal" : "info"}>{SRC[s.sourceKind]}</Pill></>}>
        {tab === "overview" && (
          <div className="col">
            {archived && (
              <div className="notice small">
                {s.userArchived
                  ? tr("アーカイブ済みです。一覧とエージェントから外れています（ファイルは残っています）", "Archived. It's off the list and isn't passed to agents (the files remain)")
                  : tr("原本が見つからないか、登録したフォルダが解除されたため一覧から外れています。原本を戻すかフォルダを登録し直すと、読み直しで戻ります", "It's off the list because the original is missing or its folder was unregistered. Put the original back or register the folder again, and it returns on reload")}
              </div>
            )}
            <KV
              items={[
                [tr("説明", "Description"), s.description || <span className="dim">{tr("なし", "None")}</span>],
                [tr("場所", "Location"), <span className="mono small">{s.bundleDisplay}</span>],
                ["hash", <span className="mono small">{shortHash(s.currentHash)}{!s.inSync && <Pill tone="amber">{tr("不一致", "Mismatch")}</Pill>}</span>],
                [tr("更新", "Updated"), fmtTime(s.updatedAt)],
              ]}
            />
            {(s.collisions ?? []).length > 0 && (
              <div className="notice notice-amber small">
                {tr("同名", "Same name")}
                {s.collisions.map((c: any) => (
                  <div key={c.id} className="mono">
                    {tr(<>{SRC[c.sourceKind]}・{c.canonicalDirectory}</>, <>{SRC[c.sourceKind]} · {c.canonicalDirectory}</>)}
                  </div>
                ))}
              </div>
            )}
            <h3><Hint text={tr("「配置済み」は読込の保証ではありません。「読み込み確認済み」はCLIの公式イベントで呼出を確認した場合だけです", "Deployed doesn't guarantee it was loaded. Load confirmed means a call was seen in the CLI's official events")}>{tr("利用状態", "Availability")}</Hint></h3>
            <table className="tbl skill-avail">
              <tbody>
                {([
                  ["claude_code", "claudeCode"],
                  ["codex", "codex"],
                ] as const).map(([adapter, key]) => {
                  const av = s.availability?.[key];
                  const en = s.enabledStates?.[key];
                  const disabled = adapter === "claude_code" ? en?.override === "off" : en?.configured === false;
                  const reachable = av && ["deployed", "read_confirmed", "disabled"].includes(av.state);
                  // 今配置しているものだけ（外したもの・置き換わった前の版は履歴なので出さない）
                  const deps = (s.deployments ?? []).filter((d: any) => d.adapter === adapter && d.state === "deployed");
                  return (
                    <tr key={adapter}>
                      <td className="nowrap">{ADAPTER[adapter]}</td>
                      <td>
                        {av ? <Pill tone={AVAIL_TONE[av.state]}>{av.label}</Pill> : <Pill>{tr("不明", "Unknown")}</Pill>}{" "}
                        <span className="small dim avail-enabled" title={av?.detail}>{en?.label ?? "—"}</span>
                        {/* 配置先（以前の「配置」タブ。DEC-20261206-remove-skill-placement-tab） */}
                        {deps.map((d: any) => {
                          const st = d.effectiveState ?? d.state;
                          return (
                            <div key={d.id} className="row small avail-deploy">
                              <span className="mono dim ellipsis" title={d.targetDisplay}>{d.targetDisplay}</span>
                              <span className="dim">r{d.artifactRevision}</span>
                              {st !== "deployed" && <Pill tone={st === "conflict" ? "red" : "muted"}>{DEPLOY_STATE[st]}</Pill>}
                              {d.state === "deployed" && (
                                <Button size="sm" variant="ghost" onClick={() => call("skill_undeploy", { deploymentId: d.id }).then(() => toast("success", tr("配置を外しました（コピーはyokeの管理領域へ移動）", "Undeployed (the copy was moved to yoke's managed area)"))).catch((e) => toast("error", errorMessage(e)))}>
                                  {tr("外す", "Remove")}
                                </Button>
                              )}
                            </div>
                          );
                        })}
                      </td>
                      <td className="avail-next">
                        {av?.next === "deploy" && (
                          <Button size="sm" variant="primary" onClick={() => setDeploy(adapter)}>
                            {tr("配置", "Deploy")}
                          </Button>
                        )}
                        {av?.next === "redeploy" && (
                          <Button size="sm" variant="primary" onClick={() => setDeploy(adapter)}>
                            {tr("配置", "Deploy")}
                          </Button>
                        )}
                        {av?.next === "enable" && (
                          <Button size="sm" variant="primary" onClick={() => setToggle({ adapter, enabled: true })}>
                            {tr("有効化", "Enable")}
                          </Button>
                        )}
                        {reachable && !disabled && (
                          <Button size="sm" onClick={() => setToggle({ adapter, enabled: false })}>
                            {tr("無効化", "Disable")}
                          </Button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            <div className="row">
              <Button onClick={() => call<any>("skill_duplicate", { id }).then((r) => { toast("success", tr("yokeにコピーを作成しました（編集できます）", "Created an editable copy in yoke")); onSelect(r.id); }).catch((e) => toast("error", errorMessage(e)))}>
                {tr("複製", "Duplicate")}
              </Button>
              <div className="spacer" />
              {(!archived || s.userArchived) && (
                <Button
                  title={archived ? undefined : tr("一覧とエージェントから外します。ファイルは削除しません。CLIへ配置中なら先に「外す」を押してください", "Removes it from the list and agents. Files aren't deleted. If it's deployed to a CLI, press Remove first")}
                  onClick={archive}
                >
                  {archived ? tr("戻す", "Restore") : tr("アーカイブ", "Archive")}
                </Button>
              )}
            </div>
          </div>
        )}
        {tab === "body" && (
          <div>
            {!editable && <Pill>{tr("読取専用", "Read-only")}</Pill>}
            {mdStale && (
              <div className="notice notice-amber small" style={{ marginBottom: 8 }}>
                {tr("別の場所で更新", "Updated elsewhere")}
              </div>
            )}
            <SkillRefPicker area={mdRef} value={md} onChange={setMd} disabled={!editable} />
            <textarea ref={mdRef} className="editor" rows={22} value={md} disabled={!editable} onChange={(e) => setMd(e.target.value)} />
            {editable && (
              <div className="row" style={{ marginTop: 8 }}>
                <Button
                  variant="primary"
                  disabled={!mdDirty}
                  onClick={() => {
                    const saving = md;
                    // 編集開始時のhashを条件にする（別の場所で更新されていれば保存しない）
                    return call<any>("skill_save_file", { id, path: "SKILL.md", content: saving, expectedHash: draft?.baseHash ?? s.skillMdHash })
                      .then(() => {
                        if (useDrafts.getState().drafts[draftKey]?.value === saving) dropDraft(draftKey);
                        toast("success", s.sourceKind === "managed" ? tr("新しい版として保存しました", "Saved as a new revision") : tr("保存しました", "Saved"));
                      })
                      .catch((e) => toast("error", errorMessage(e)));
                  }}
                >
                  {tr("保存", "Save")}
                </Button>
                {mdDirty && (
                  <>
                    <span className="small" style={{ color: "var(--amber)" }} title={tr("画面を移動しても残ります", "Kept when you switch screens")}>{tr("未保存", "Unsaved")}</span>
                    <Button size="sm" variant="ghost" onClick={async () => { if (await askDiscard(s.name)) dropDraft(draftKey); }}>
                      {tr("破棄", "Discard")}
                    </Button>
                  </>
                )}
              </div>
            )}
          </div>
        )}
        {tab === "preview" && <MarkdownFile text={md} />}
        {tab === "files" && (
          <div>
            <table className="tbl">
              <tbody>
                {(s.files ?? []).map((f: any) => (
                  <tr key={f.path} className="click" onClick={() => !f.symlink && call("skill_file_read", { id, path: f.path }).then(setFile).catch((e) => toast("error", errorMessage(e)))}>
                    <td className="mono small">{f.path}</td>
                    <td className="num dim small">{f.size}B</td>
                    <td>
                      {f.symlink && <Pill tone={f.escapesRoot ? "red" : "muted"}>{f.escapesRoot ? tr("ルート外", "Outside root") : "symlink"}</Pill>}
                      {(f.executable || f.path.startsWith("scripts/")) && <Pill tone="amber">{tr("スクリプト", "Script")}</Pill>}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {file && <SkillFile file={file} onClose={() => setFile(null)} />}
          </div>
        )}
        {tab === "history" && (
          <table className="tbl">
            <tbody>
              {(s.revisions ?? []).map((r: any) => (
                <tr key={r.revision}>
                  <td>
                    <Pill>r{r.revision}</Pill>
                  </td>
                  <td>{r.note}</td>
                  <td className="mono dim small">{shortHash(r.bundleHash)}</td>
                  <td className="dim small">{fmtTime(r.createdAt)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {tab === "compat" && (
          <div className="col">
            <div className="row">
              <Button size="sm" title={tr("構造だけを検査します（LLM・外部コマンドは実行しません）", "Checks structure only (doesn't run an LLM or external commands)")} onClick={() => call("skill_validate", { id }).then(() => toast("success", tr("構造チェックを実行しました（スクリプトは実行していません）", "Ran the structure check (scripts weren't run)")))}>
                {tr("チェック", "Check")}
              </Button>
            </div>
            {(s.check?.compatibility ?? []).map((c: any) => (
              <div key={c.adapter} className="notice">
                {tr(<><b>{ADAPTER[c.adapter]}</b>：<Pill tone={c.status === "compatible" ? "teal" : c.status === "partial" ? "amber" : "red"}>{({ compatible: "互換", partial: "一部非対応", incompatible: "非互換" } as any)[c.status]}</Pill></>, <><b>{ADAPTER[c.adapter]}</b>: <Pill tone={c.status === "compatible" ? "teal" : c.status === "partial" ? "amber" : "red"}>{({ compatible: "Compatible", partial: "Partly unsupported", incompatible: "Incompatible" } as any)[c.status]}</Pill></>)}
                {c.notes.map((n: string) => (
                  <div key={n} className="small">
                    {tr(<>・{n}</>, <>• {n}</>)}
                  </div>
                ))}
              </div>
            ))}
            {diags.length === 0 && <div className="dim">{tr("指摘なし", "No issues")}</div>}
            {diags.map((d: any, i: number) => (
              <div key={i} className="row small">
                <Pill tone={d.severity === "error" ? "red" : d.severity === "warning" ? "amber" : "muted"}>{({ error: tr("エラー", "Error"), warning: tr("警告", "Warning"), info: tr("情報", "Info") } as any)[d.severity]}</Pill>
                {d.adapter && <Pill>{ADAPTER[d.adapter]}</Pill>}
                <span>{d.message}</span>
              </div>
            ))}
          </div>
        )}
        {tab === "usage" && (
          <div>
            {(s.invocations ?? []).length === 0 ? (
              <div className="dim" title={tr("CLIの公式イベントで確認できた呼出だけを記録します", "Records only calls confirmed by the CLI's official events")}>{tr("なし", "None")}</div>
            ) : (
              <table className="tbl">
                <tbody>
                  {s.invocations.map((v: any) => (
                    <tr key={v.id}>
                      <td>{v.taskTitle}</td>
                      <td>{tr(<>版 {v.skillRevision ? `r${v.skillRevision}` : "不明"}</>, <>Revision {v.skillRevision ? `r${v.skillRevision}` : "unknown"}</>)}</td>
                      <td className="mono dim small">{v.nativeCallId ?? "—"}</td>
                      <td className="dim small">{fmtRelative(v.observedAt)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}
        {deploy && <SkillDeployModal id={id} initialAdapter={deploy} onClose={() => setDeploy(null)} />}
        {toggle && <ToggleModal id={id} adapter={toggle.adapter} enabled={toggle.enabled} onClose={() => setToggle(null)} />}
      </Card>
    </div>
  );
}

/** 補助ファイルの表示。Markdown は整えて出し、文字のままにも切り替えられる */
function SkillFile({ file, onClose }: { file: any; onClose: () => void }) {
  const [source, setSource] = useState(false);
  const markdown = !file.binary && fileKindOf(file.path) === "markdown";
  return (
    <Modal
      wide
      title={file.path}
      onClose={onClose}
      footer={markdown && <Button onClick={() => setSource(!source)}>{source ? tr("プレビュー", "Preview") : tr("原文", "Source")}</Button>}
    >
      {file.binary ? <div className="dim">{tr("バイナリ", "Binary")}</div> : markdown && !source ? <MarkdownFile text={file.text} /> : <pre className="diff" style={{ padding: 8, whiteSpace: "pre-wrap" }}>{file.text}</pre>}
    </Modal>
  );
}

function SkillDeployModal({ id, initialAdapter = "claude_code", onClose }: { id: string; initialAdapter?: string; onClose: () => void }) {
  const toast = useUi((s) => s.toast);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  const [adapter, setAdapter] = useState(initialAdapter);
  const [target, setTarget] = useState("personal");
  const [projectId, setProjectId] = useState("");
  const [plan, setPlan] = useState<any>(null);
  const [err, setErr] = useState<unknown>(null);
  return (
    <Modal
      wide
      title={tr("配置", "Deploy")}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          {!plan ? (
            <Button
              variant="primary"
              onClick={() => {
                setErr(null);
                call("skill_deploy_plan", { id, adapter, target, projectId: target === "project" ? projectId || projects.data?.[0]?.id : null }).then(setPlan).catch(setErr);
              }}
            >
              {tr("確認", "Review")}
            </Button>
          ) : (
            <Button
              variant="primary"
              onClick={() =>
                call("skill_deploy_apply", { planId: plan.planId })
                  .then(() => {
                    toast("success", tr("配置しました（CLIの新しいセッションから使えます）", "Deployed (available in new CLI sessions)"));
                    onClose();
                  })
                  .catch((e) => {
                    setErr(e);
                    setPlan(null);
                  })
              }
            >
              {tr("配置", "Deploy")}
            </Button>
          )}
        </>
      }
    >
      <ErrorBox error={err} />
      <div className="grid grid-3">
        <Field label="CLI">
          <select value={adapter} onChange={(e) => { setAdapter(e.target.value); setPlan(null); }}>
            <option value="claude_code">Claude Code</option>
            <option value="codex">Codex</option>
          </select>
        </Field>
        <Field label={tr("配置先", "Deploy to")}>
          <select value={target} onChange={(e) => { setTarget(e.target.value); setPlan(null); }}>
            <option value="personal">{tr("個人", "Personal")}</option>
            <option value="project">{tr("プロジェクト", "Project")}</option>
          </select>
        </Field>
        {target === "project" && (
          <Field label={tr("プロジェクト", "Project")}>
            <select value={projectId} onChange={(e) => { setProjectId(e.target.value); setPlan(null); }}>
              {(projects.data ?? []).map((p) => (
                <option key={p.id} value={p.id}>
                  {p.displayName}
                </option>
              ))}
            </select>
          </Field>
        )}
      </div>
      {plan && (
        <div className="col">
          <KV items={[[tr("配置先", "Deploy to"), <span className="mono">{plan.destDisplay}</span>], [tr("操作", "Operation"), plan.replace ? tr("更新", "Update") : tr("新規", "New")], [tr("反映", "Takes effect"), plan.timing]]} />
          {plan.compatibility && (
            <div className="small">
              {tr(<>互換性: {({ compatible: "互換", partial: "一部非対応", incompatible: "非互換" } as any)[plan.compatibility.status]} {plan.compatibility.notes.join(" / ")}</>, <>Compatibility: {({ compatible: "Compatible", partial: "Partly unsupported", incompatible: "Incompatible" } as any)[plan.compatibility.status]} {plan.compatibility.notes.join(" / ")}</>)}
            </div>
          )}
          <div className="mono small">
            {plan.files.map((f: any) => (
              <div key={f.path}>{f.path}</div>
            ))}
          </div>
          {plan.notes.map((n: string) => (
            <div key={n} className="dim small">
              {tr(<>・{n}</>, <>• {n}</>)}
            </div>
          ))}
        </div>
      )}
    </Modal>
  );
}

function ToggleModal({ id, adapter, enabled, onClose }: { id: string; adapter: string; enabled: boolean; onClose: () => void }) {
  const toast = useUi((s) => s.toast);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  const [projectId, setProjectId] = useState("");
  const [plan, setPlan] = useState<any>(null);
  const [err, setErr] = useState<unknown>(null);
  return (
    <Modal
      wide
      title={tr(`${ADAPTER[adapter]}：${enabled ? "有効化" : "無効化"}`, `${ADAPTER[adapter]}: ${enabled ? "Enable" : "Disable"}`)}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          {!plan ? (
            <Button variant="primary" onClick={() => call("skill_toggle_plan", { id, adapter, enabled, projectId: projectId || null }).then(setPlan).catch(setErr)}>
              {tr("確認", "Review")}
            </Button>
          ) : (
            <Button
              variant="primary"
              onClick={() =>
                call("skill_toggle_apply", { planId: plan.planId })
                  .then(() => {
                    toast("success", tr("設定を変更しました（CLIの再起動が必要な場合があります）", "Settings changed (you may need to restart the CLI)"));
                    onClose();
                  })
                  .catch((e) => {
                    setErr(e);
                    setPlan(null);
                  })
              }
            >
              {tr("保存", "Save")}
            </Button>
          )}
        </>
      }
    >
      <ErrorBox error={err} />
      {adapter === "claude_code" && (
        <Field label={tr("範囲", "Scope")} hint={tr("個人：~/.claude/settings.json、プロジェクト：settings.local.json", "Personal: ~/.claude/settings.json, project: settings.local.json")}>
          <select value={projectId} onChange={(e) => { setProjectId(e.target.value); setPlan(null); }}>
            <option value="">{tr("個人", "Personal")}</option>
            {(projects.data ?? []).map((p) => (
              <option key={p.id} value={p.id}>
                {p.displayName}
              </option>
            ))}
          </select>
        </Field>
      )}
      {plan && (
        <>
          <div className="mono small" style={{ marginBottom: 6 }}>
            {plan.target}
          </div>
          {plan.notes.map((n: string) => (
            <div key={n} className="dim small">
              {tr(<>・{n}</>, <>• {n}</>)}
            </div>
          ))}
          <LineDiffView diff={plan.diff} />
        </>
      )}
    </Modal>
  );
}

function SourceModal({ onClose }: { onClose: () => void }) {
  const toast = useUi((s) => s.toast);
  const projects = useQuery(["projects"], () => call<any[]>("project_list", {}), []);
  const [projectId, setProjectId] = useState("");
  const c = useQuery(["skills"], () => call<any[]>("skill_source_candidates", { projectId: projectId || null }), [projectId]);
  return (
    <Modal wide title={tr("登録", "Register")} onClose={onClose}>
      <Field label={tr("プロジェクト", "Project")}>
        <select value={projectId} onChange={(e) => setProjectId(e.target.value)}>
          <option value="">{tr("個人", "Personal")}</option>
          {(projects.data ?? []).map((p) => (
            <option key={p.id} value={p.id}>
              {p.displayName}
            </option>
          ))}
        </select>
      </Field>
      <table className="tbl">
        <tbody>
          {(c.data ?? []).map((x) => (
            <tr key={x.path}>
              <td>{x.label}</td>
              <td className="mono small">{x.displayPath}</td>
              <td>{!x.exists && <span className="dim">—</span>}</td>
              <td>
                {x.registeredId ? (
                  <Pill tone="done">{tr("登録済み", "Registered")}</Pill>
                ) : x.exists ? (
                  <Button size="sm" onClick={() => call("skill_source_add_candidate", { projectId: projectId || null, path: x.path }).then(() => toast("success", tr("登録しました", "Registered"))).catch((e) => toast("error", errorMessage(e)))}>
                    {tr("登録", "Register")}
                  </Button>
                ) : null}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="row" style={{ marginTop: 10 }}>
        <Button
          onClick={() =>
            call<any>("skill_source_add_dialog", {})
              .then((r) => {
                if (!r?.cancelled) toast("success", tr("登録しました", "Registered"));
              })
              .catch((e) => toast("error", errorMessage(e)))
          }
        >{tr("フォルダを選ぶ", "Choose folder")}</Button>
      </div>
    </Modal>
  );
}

function CreateSkill({ onClose, onCreated }: { onClose: () => void; onCreated: (id: string) => void }) {
  const toast = useUi((s) => s.toast);
  const [name, setName] = useState("");
  const [desc, setDesc] = useState("");
  const [body, setBody] = useState("");
  const bodyRef = useRef<HTMLTextAreaElement>(null);
  return (
    <Modal
      title={tr("新しいスキル", "New skill")}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button variant="primary" disabled={!name || !desc} onClick={() => call<any>("skill_create", { name, description: desc, body }).then((r) => onCreated(r.id)).catch((e) => toast("error", errorMessage(e)))}>
            {tr("作成", "Create")}
          </Button>
        </>
      }
    >
      <Field label={tr("名前", "Name")} hint={tr("小文字英数字とハイフン", "Lowercase letters, digits, and hyphens")}>
        <input placeholder="project-review" value={name} onChange={(e) => setName(e.target.value)} />
      </Field>
      <Field label={tr("説明", "Description")} hint={tr("いつ使うか（CLIがスキルを選ぶ手がかり）", "When to use it (helps the CLI choose the skill)")}>
        <input value={desc} onChange={(e) => setDesc(e.target.value)} />
      </Field>
      <Field label={tr("本文", "Body")}>
        <textarea ref={bodyRef} rows={8} value={body} onChange={(e) => setBody(e.target.value)} />
      </Field>
      <SkillRefPicker area={bodyRef} value={body} onChange={setBody} />
    </Modal>
  );
}
