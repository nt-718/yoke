use crate::*;

// ---- 管理実行（DEC-20261226-task-orchestration） ----
// 開始・停止・再開・取消・承認は、画面だけの操作。制御ソケットには同じ名前の口を置かない。
command!(execution_list(task_id: String) |core| core.execution_list(&task_id));
command!(executions_waiting() | core | core.executions_waiting());
command!(execution_get(id: String) |core| core.execution_get(&ExecutionCaller::Human, &id));
command!(execution_for_run(run_id: String) |core| core.execution_for_run(&run_id));
command!(execution_events(id: String, after: i64) |core| core.execution_events(&ExecutionCaller::Human, &id, after));
command!(execution_artifact(id: String, artifact_id: String, version: i64) |core| core.execution_artifact(&ExecutionCaller::Human, &id, &artifact_id, version));
command!(execution_start(request_id: String, plan_id: String) |core| core.execution_start(&request_id, &plan_id));
command!(execution_pause(request: Value) |core| core.execution_pause(&request));
command!(execution_resume(request: Value) |core| core.execution_resume(&request));
command!(execution_cancel(request: Value) |core| core.execution_cancel(&request));
command!(execution_decide(request: Value) |core| core.execution_decide(&request));
