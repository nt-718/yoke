// プロジェクトの「文脈」タブ（DEC-20261205-instruction-file-diagnosis）：CLI が自分で読む指示ファイルの大きさと、見直しの候補。
// 直すときは yoke が診断から中身を作り、差分と注意を見せてから、元の中身を残して保存する。
import { useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { Button, Card, Empty, ErrorBox, LineDiffView, Loading, Modal, Pill } from "../../shared/ui";
import { fmtTokens } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { openFileView } from "../workspace/actions";
import { approx, scopeLabel } from "./ContextEstimate";

const LOAD_LABEL = (): Record<string, string> => ({
  start: tr("起動時", "At start"),
  conditional: tr("条件つき", "Conditional"),
  skipped: tr("読まない", "Not loaded"),
});

const KIND_LABEL = (): Record<string, string> => ({
  large: tr("大きい", "Large"),
  bigSection: tr("大きな節", "Big section"),
  duplicate: tr("重複", "Duplicate"),
  duplicateAcross: tr("ファイル間の重複", "Duplicate across files"),
  missingImport: tr("見つからない取り込み", "Missing import"),
});

export function ContextPanel({ projectId }: { projectId: string }) {
  const [agent, setAgent] = useState("");
  const agents = useQuery(["profiles"], () => call<any[]>("profile_list"), []);
  const q = useQuery(["context", "knowledge"], () => call<any>("context_check", { request: { projectId, profileId: agent || null } }), [projectId, agent]);
  const [fixing, setFixing] = useState<string | null>(null);
  const target = `project:${projectId}`;
  return (
    <>
      <Card
        actions={
          <select value={agent} onChange={(e) => setAgent(e.target.value)} aria-label={tr("エージェント", "Agent")} title={tr("エージェントの「読み込む文脈」で見る", "View with an agent's Context to load setting")}>
            <option value="">{tr("エージェントなし（設定の既定）", "No agent (settings default)")}</option>
            {(agents.data ?? []).filter((a: any) => !a.archivedAt).map((a: any) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
        }
      >
        <ErrorBox error={q.error} onRetry={q.reload} />
        {!q.data ? (
          !q.error && <Loading />
        ) : (
          <>
            <div className="small" style={{ marginBottom: 8 }}>
              <span className="mono">{q.data.cwd}</span>
              <span className="dim">
                {tr(` ・起動時 ${approx(q.data.startTokens)}・条件つき ${approx(q.data.conditionalTokens)}（CLI 本体は含まない）`, ` · ${approx(q.data.startTokens)} at start · ${approx(q.data.conditionalTokens)} conditional (not counting the CLI itself)`)}
              </span>
            </div>
            {q.data.files.length === 0 ? (
              <Empty title={tr("CLI が読む指示ファイルはありません", "The CLI reads no instruction files")} />
            ) : (
              <table className="tbl ctx-tbl">
                <thead>
                  <tr>
                    <th>{tr("ファイル", "File")}</th>
                    <th />
                    <th>{tr("読み込み", "Load")}</th>
                    <th className="num">{tr("トークン", "Tokens")}</th>
                  </tr>
                </thead>
                <tbody>
                  {q.data.files.map((f: any) => (
                    <tr key={f.path} className="click" onClick={() => openFileView(target, f.path)} title={tr("ワークスペースで開く", "Open in workspace")}>
                      <td className="fill">
                        <div className="mono small ellipsis" title={f.path}>
                          {f.label}
                        </div>
                        {f.note && <div className="dim small ellipsis">{f.note}</div>}
                      </td>
                      <td className="nowrap">
                        {scopeLabel(f.scope) && <Pill tone={f.scope === "everywhere" ? "amber" : "muted"}>{scopeLabel(f.scope)}</Pill>} {f.tracked && <Pill title={tr("Git で共有しているファイル", "Shared through Git")}>git</Pill>}
                      </td>
                      <td className={`nowrap ${f.load === "start" ? "" : "dim"}`}>{LOAD_LABEL()[f.load] ?? f.load}</td>
                      <td className="num small">{fmtTokens(f.tokens)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {q.data.notes.map((n: string, i: number) => (
              <div key={i} className="dim small" style={{ marginTop: 4 }}>
                {n}
              </div>
            ))}
          </>
        )}
      </Card>
      {q.data && (
        <Card title={tr(`見直しの候補（${q.data.findings.length}件）`, `To review (${q.data.findings.length})`)}>
          {q.data.findings.length === 0 ? (
            <Empty title={tr("なし", "None")} />
          ) : (
            <div className="col">
              {q.data.findings.map((f: any) => (
                <div key={f.id} className="ctx-finding row">
                  <div className="grow">
                    <div>
                      <Pill tone={f.kind === "large" || f.kind === "bigSection" ? "amber" : "muted"}>{KIND_LABEL()[f.kind] ?? f.kind}</Pill> <span className="mono small">{f.label}{f.line ? `:${f.line}` : ""}</span>
                    </div>
                    <div className="small">{f.message}</div>
                    {f.detail && f.kind !== "bigSection" && <div className="dim small mono ellipsis" title={f.detail}>{f.detail}</div>}
                  </div>
                  {f.fix && (
                    <Button size="sm" onClick={() => setFixing(f.id)}>
                      {f.fix === "moveSection" ? tr("ライブラリへ移す", "Move to the library") : f.fix === "removeImport" ? tr("取り込みを消す", "Remove the import") : tr("重複を消す", "Remove the duplicate")}
                    </Button>
                  )}
                </div>
              ))}
            </div>
          )}
        </Card>
      )}
      {fixing && <FixDialog projectId={projectId} profileId={agent || null} findingId={fixing} onClose={() => setFixing(null)} onDone={() => q.reload()} />}
    </>
  );
}

const scopeName = (k: string) => (k === "personal" ? tr("共通", "common") : tr("このプロジェクト", "this project"));

function FixDialog({ projectId, profileId, findingId, onClose, onDone }: { projectId: string; profileId: string | null; findingId: string; onClose: () => void; onDone: () => void }) {
  const toast = useUi((s) => s.toast);
  const plan = useQuery([], () => call<any>("context_fix_plan", { request: { projectId, profileId, findingId } }), [findingId]);
  const [busy, setBusy] = useState(false);
  const apply = async () => {
    setBusy(true);
    try {
      const r = await call<any>("context_fix_apply", { planId: plan.data.planId });
      toast("info", tr(`直しました。元の中身は ${r.backup} に残しました`, `Fixed. The original is kept at ${r.backup}`));
      onDone();
      onClose();
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const p = plan.data;
  return (
    <Modal
      title={p ? tr(`${p.fixLabel}：${p.path}`, `${p.fixLabel}: ${p.path}`) : tr("直す", "Fix")}
      onClose={onClose}
      wide
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button variant="primary" disabled={!p || busy} onClick={apply}>
            {tr("直す", "Fix")}
          </Button>
        </>
      }
    >
      <ErrorBox error={plan.error} />
      {!p ? (
        !plan.error && <Loading />
      ) : (
        <div className="col">
          {p.knowledge && (
            <div className="notice small">
              {tr(`ライブラリに「${p.knowledge.title}」を作ります（常に渡す・必要なときだけ・${scopeName(p.knowledge.scopeKind)}）`, `Creates “${p.knowledge.title}” in the library (always pass, only when needed, ${scopeName(p.knowledge.scopeKind)})`)}
            </div>
          )}
          {(p.warnings ?? []).map((w: string, i: number) => (
            <div key={i} className="notice notice-amber small">
              {w}
            </div>
          ))}
          <LineDiffView diff={p.diff} />
        </div>
      )}
    </Modal>
  );
}
