// タスクの起動の設定（DEC-20261205-task-agent-model-mode）：新しい作業・タスク詳細で選ぶエージェント・モデル・権限モード・effort（DEC-20261218-reasoning-effort）。純粋関数。
// 空の項目は「既定」（エージェントはプロジェクトの既定、モデルはエージェント→設定の既定、モードは CLI の既定）。
// Codex は対象外（エージェントが Codex ならモデル・モードは出さない・送らない）。
import { tr } from "../../shared/i18n";
import { MODEL_ALIASES } from "../assistant/context";
import { modeLabel } from "../sessions/switchModes";

export interface LaunchFields {
  profileId: string;
  model: string;
  permissionMode: string;
  /** 推論の労力（DEC-20261218-reasoning-effort）。空は既定 */
  effort: string;
}

export const EMPTY_LAUNCH: LaunchFields = { profileId: "", model: "", permissionMode: "", effort: "" };

export { EFFORT_LEVELS } from "../sessions/switchModes";

/** 選べる権限モード（確認をすべて省く bypassPermissions は出さない） */
export const LAUNCH_MODES = ["default", "acceptEdits", "plan", "auto"] as const;

export const LAUNCH_MODELS = MODEL_ALIASES;

/** task.launch（null・欠けた項目あり）を欄の値にする */
export function launchFields(l: any): LaunchFields {
  const s = (v: unknown) => (typeof v === "string" ? v : "");
  return { profileId: s(l?.profileId), model: s(l?.model), permissionMode: s(l?.permissionMode), effort: s(l?.effort) };
}

/** 保存する値。Codex ならモデル・モード・effort は既定にする。すべて既定なら null（保存しない） */
export function launchPatch(f: LaunchFields, codex: boolean): { profileId: string | null; model: string | null; permissionMode: string | null; effort: string | null } | null {
  const v = (s: string | undefined) => (!s || s.trim() === "" ? null : s.trim());
  const out = { profileId: v(f.profileId), model: codex ? null : v(f.model), permissionMode: codex ? null : v(f.permissionMode), effort: codex ? null : v(f.effort) };
  return out.profileId === null && out.model === null && out.permissionMode === null && out.effort === null ? null : out;
}

export function sameLaunch(a: LaunchFields, b: LaunchFields): boolean {
  return a.profileId === b.profileId && a.model === b.model && a.permissionMode === b.permissionMode && (a.effort ?? "") === (b.effort ?? "");
}

/** 1行の要約：「レビュー係 · opus · 計画（plan）」。既定は「既定のモデル（sonnet）」のように中身も出す */
export function launchSummary(f: LaunchFields, ctx: { agentName: string | null; defaultModel: string | null; codex: boolean }): string {
  const parts = [ctx.agentName ?? tr("エージェントなし", "No agent")];
  if (!ctx.codex) {
    parts.push(f.model || (ctx.defaultModel ? tr(`既定のモデル（${ctx.defaultModel}）`, `Default model (${ctx.defaultModel})`) : tr("CLIの既定のモデル", "CLI's default model")));
    parts.push(f.permissionMode ? modeLabel(f.permissionMode) : tr("既定のモード", "Default mode"));
    // effort は選んだときだけ出す（既定は CLI の設定で、中身が分からないため）
    if (f.effort) parts.push(`effort ${f.effort}`);
  }
  return parts.join(" · ");
}
