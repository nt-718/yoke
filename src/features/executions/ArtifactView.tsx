// 成果物の版の中身と、前の版との差分（DEC-20261226-task-orchestration）。中身は信頼しない表示データなので、そのままの文字で出す。
import { useState } from "react";
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { tr } from "../../shared/i18n";
import { ErrorBox, LineDiffView, Loading, Modal, Tabs } from "../../shared/ui";

export interface ArtifactRef {
  artifactId: string;
  version: number;
}

export function ArtifactBody({ execId, a }: { execId: string; a: ArtifactRef }) {
  const [tab, setTab] = useState<"content" | "diff">("content");
  const q = useQuery([], () => call<any>("execution_artifact", { id: execId, artifactId: a.artifactId, version: a.version }), [execId, a.artifactId, a.version]);
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Loading />;
  const d = q.data;
  return (
    <>
      {d.summary && <div className="small">{d.summary}</div>}
      {d.path && <div className="dim mono small">{d.path}</div>}
      {d.diff && <Tabs tabs={[{ id: "content", label: tr("内容", "Content") }, { id: "diff", label: tr(`v${a.version - 1} からの差分`, `Changes since v${a.version - 1}`) }]} value={tab} onChange={setTab} />}
      {tab === "diff" && d.diff ? <LineDiffView diff={d.diff} /> : <pre className="exec-artifact">{d.content}</pre>}
    </>
  );
}

export function ArtifactView({ execId, a, onClose }: { execId: string; a: ArtifactRef; onClose: () => void }) {
  return (
    <Modal wide title={tr(`成果物 ${a.artifactId} v${a.version}`, `Result ${a.artifactId} v${a.version}`)} onClose={onClose}>
      <ArtifactBody execId={execId} a={a} />
    </Modal>
  );
}
