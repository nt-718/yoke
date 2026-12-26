// 任せていることの一覧（DEC-20261226-hand-off）。件数・サイドメニュー・ホーム・会話が、この1つを使う。
import { call } from "../../shared/api/ipc";
import { useQuery, type QueryState } from "../../shared/api/useQuery";
import type { ActiveWork } from "./active";

export function useActiveWork(): QueryState<ActiveWork[]> {
  return useQuery(["executions", "tasks", "runs", "profiles"], () => call<ActiveWork[]>("executions_active"), []);
}
