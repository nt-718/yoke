// 「作成して開始」（DEC-20261126-request-as-first-message）：起動ダイアログを省いて、作ったテーマでそのまま起動する。
// CLI・エージェント（プロファイル）はプロジェクトの既定（未設定ならClaude Code・エージェントなし）、連携は設定の既定を使う。
// 確認が要る点があるときだけ起動ダイアログを開く。
import { tr } from "../../shared/i18n";
import type { ManagedPolicy } from "../executions/model";

/** 起動計画の要求。adapterを省くとRust側がプロジェクトの既定のCLIを使う。
 * profileId はタスクの起動の設定で選んだエージェント（空ならプロジェクトの既定）。モデル・モードはRust側がタスクから読む（DEC-20261205-task-agent-model-mode） */
export function quickLaunchRequest(taskId: string, unitId: string | undefined, project: { defaultProfileId?: string | null } | null | undefined, profileId = "", managed: ManagedPolicy | null = null) {
  return {
    taskId,
    profileId: profileId || project?.defaultProfileId || null,
    workspace: unitId ? { kind: "unit", id: unitId } : { kind: "project" },
    setTaskInProgress: true,
    initialPrompt: true,
    rows: 40,
    cols: 140,
    ...(managed ? { managed } : {}),
  };
}

/**
 * ダイアログを省けない理由（空ならそのまま起動してよい）。連携の警告、エージェントの注意、依頼文を送れない理由。
 * タスクで人が選んだ権限モード（auto など。出どころ task）の注意は、選ぶ欄に書いてあるので止めない（DEC-20261218-auto-mode-without-confirm）
 */
export function quickLaunchBlockers(preview: any, hasObjective: boolean): string[] {
  const out: string[] = [];
  for (const w of preview?.integration?.warnings ?? []) out.push(String(w));
  for (const i of preview?.profileIssues ?? []) {
    if (i?.severity === "error") out.push(String(i.message));
    else if (i?.severity === "warning" && i?.origin !== "task") out.push(String(i.message));
  }
  const ip = preview?.initialPrompt;
  if (hasObjective && ip && !ip.send) out.push(tr(`頼むことを送れません（${ip.reason ?? "理由不明"}）`, `The request can't be sent (${ip.reason ?? "unknown reason"})`));
  return out;
}

/** 選んだ作業フォルダが本線のクローン（それを含む基準フォルダも）か。Gitのリポジトリがないプロジェクトは対象外（DEC-20261203-try-on-main-clone） */
export function onMainClone(ws: string, repoCount: number): boolean {
  return repoCount > 0 && (ws === "project" || ws.startsWith("repo:"));
}

/** 再開する会話のこれまでのrun（新しい順）。表示中ならそのペインで続ける（DEC-20261205-resume-in-previous-view） */
export function previousRuns(task: { sessions?: { sessionId: string; runId: string; startedAt?: string }[] }, sessionId: string): string[] {
  return (task.sessions ?? [])
    .filter((r) => r.sessionId === sessionId)
    .sort((a, b) => String(b.startedAt ?? "").localeCompare(String(a.startedAt ?? "")))
    .map((r) => r.runId);
}
