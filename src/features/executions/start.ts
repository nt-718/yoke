// 起動の計画を始める。管理実行の計画は、専用の口（execution_start）からだけ始まる（DEC-20261226-task-orchestration）。
import { call, newRequestId } from "../../shared/api/ipc";

export function startPlan(preview: { planId: string; managed?: unknown }): Promise<{ runId: string }> {
  return call(preview.managed ? "execution_start" : "session_launch", { requestId: newRequestId(), planId: preview.planId });
}
