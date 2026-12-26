// ダッシュボードの「管理実行の確認待ち」（DEC-20261226-task-orchestration）。CLI の権限の確認（対応待ち）とは別に出す。
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { fmtRelative } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { Button, Card, ErrorBox, Hint, Pill } from "../../shared/ui";
import { useUi } from "../../app/navigation/store";
import { waitingLabel } from "./model";

export function WaitingList({ projectId }: { projectId: string }) {
  const navigate = useUi((s) => s.navigate);
  const q = useQuery(["executions", "tasks"], () => call<any[]>("executions_waiting"), []);
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  const rows = (q.data ?? []).filter((r) => !projectId || r.projectId === projectId);
  if (rows.length === 0) return null;
  return (
    <Card title={<Hint text={tr("計画・成果物・完了の承認。CLI の権限の確認とは別です", "Approvals of plans, results and completion. Separate from the CLI's permission prompts")}>{tr("管理実行の確認待ち", "Managed tasks needing you")}</Hint>} actions={<span className="dim small">{rows.length}</span>}>
      <div className="attn-list">
        {rows.map((r) => (
          <div key={r.id} className="attn" onClick={() => navigate({ screen: "task", id: r.taskId })}>
            <div className="row">
              <Pill tone="amber">{waitingLabel(r.waitingFor)}</Pill>
              <b className="ellipsis grow">{r.taskTitle}</b>
              <span className="dim small nowrap">{fmtRelative(r.updatedAt)}</span>
            </div>
            <div className="row">
              <span className="dim small ellipsis grow">{[r.projectName, r.stopReason?.text].filter(Boolean).join(" · ")}</span>
              <Button size="sm" variant="primary" onClick={() => navigate({ screen: "task", id: r.taskId })}>
                {tr("開く", "Open")}
              </Button>
            </div>
          </div>
        ))}
      </div>
    </Card>
  );
}
