// タスクの起動の設定（DEC-20261205-task-agent-model-mode）の欄：エージェント・モデル・権限モード・effort（DEC-20261218-reasoning-effort）。新しい作業とタスク詳細で使う。
// 空は「既定」。エージェントが Codex ならモデル・モードは出さない（この見直しでは Codex を対象にしない）。
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { Field } from "../../shared/ui";
import { tr } from "../../shared/i18n";
import { modeLabel } from "../sessions/switchModes";
import { skipsProjectContext, skipsProjectNote } from "../context/cliContext";
import { EFFORT_LEVELS, LAUNCH_MODELS, LAUNCH_MODES, launchSummary, type LaunchFields } from "../tasks/taskLaunch";

export interface LaunchContext {
  /** 使われるエージェントの名前（選んだもの、なければプロジェクトの既定）。なしなら null */
  agentName: string | null;
  codex: boolean;
  /** 使われるエージェントが、プロジェクトの CLAUDE.md・スキルを読まない（DEC-20261219-agents-behavior-knowledge-project） */
  skipsProject: boolean;
  /** 「既定」のときに使われるモデル（エージェントのモデル、なければ設定の既定） */
  defaultModel: string | null;
  profiles: any[];
  projectAgentName: string | null;
}

export function useLaunchContext(f: LaunchFields, project: { defaultProfileId?: string | null; defaultAdapter?: string | null } | null | undefined): LaunchContext {
  const profiles = useQuery(["profiles"], () => call<any[]>("profile_list"), []);
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  const list = profiles.data ?? [];
  const projectAgent = list.find((p) => p.id === project?.defaultProfileId) ?? null;
  const agent = f.profileId ? (list.find((p) => p.id === f.profileId) ?? null) : projectAgent;
  const adapter: string = agent?.config?.adapter ?? project?.defaultAdapter ?? "claude_code";
  const codex = adapter === "codex";
  const agentModel = String(agent?.config?.model ?? "").trim();
  const settingModel = String(settings.data?.defaultModelClaude ?? "").trim();
  return { agentName: agent?.name ?? null, codex, skipsProject: skipsProjectContext(agent?.config), defaultModel: agentModel || settingModel || null, profiles: list, projectAgentName: projectAgent?.name ?? null };
}

export function launchText(f: LaunchFields, ctx: LaunchContext): string {
  return launchSummary(f, ctx);
}

/** エージェント・モデル・モードの選択欄 */
export function LaunchSelects({ value, onChange, ctx }: { value: LaunchFields; onChange: (v: LaunchFields) => void; ctx: LaunchContext }) {
  return (
    <>
      <Field label={tr("エージェント", "Agent")} note={ctx.skipsProject ? skipsProjectNote() : undefined}>
        <select value={value.profileId} onChange={(e) => onChange({ ...value, profileId: e.target.value })}>
          <option value="">{ctx.projectAgentName ? tr(`プロジェクトの既定（${ctx.projectAgentName}）`, `Project default (${ctx.projectAgentName})`) : tr("プロジェクトの既定（なし）", "Project default (none)")}</option>
          {ctx.profiles.map((p) => (
            <option key={p.id} value={p.id}>
              {tr(<>{p.name}（{p.config?.adapter === "codex" ? "Codex" : "Claude Code"}）</>, <>{p.name} ({p.config?.adapter === "codex" ? "Codex" : "Claude Code"})</>)}
            </option>
          ))}
        </select>
      </Field>
      {!ctx.codex && (
        <>
          <Field label={tr("モデル", "Model")}>
            <select value={value.model} onChange={(e) => onChange({ ...value, model: e.target.value })}>
              <option value="">{ctx.defaultModel ? tr(`既定（${ctx.defaultModel}）`, `Default (${ctx.defaultModel})`) : tr("既定（CLIの設定）", "Default (CLI setting)")}</option>
              {LAUNCH_MODELS.map((m) => (
                <option key={m} value={m}>
                  {m}
                </option>
              ))}
            </select>
          </Field>
          <Field label={tr("権限モード", "Permission mode")} hint={value.permissionMode === "auto" ? tr("CLIが許可するかを判断します（人の確認を待たずに進みます）。ここで選んだら「開始」はそのまま起動します", "The CLI decides on permissions (it goes ahead without waiting for you). Chosen here, Start launches right away") : undefined}>
            <select value={value.permissionMode} onChange={(e) => onChange({ ...value, permissionMode: e.target.value })}>
              <option value="">{tr("既定（CLIの設定）", "Default (CLI setting)")}</option>
              {LAUNCH_MODES.map((m) => (
                <option key={m} value={m}>
                  {modeLabel(m)}
                </option>
              ))}
            </select>
          </Field>
          <Field label="effort" hint={tr("推論の労力。高いほど深く考え、時間と使用量が増えます", "Reasoning effort. Higher thinks harder and takes more time and usage")}>
            <select value={value.effort ?? ""} onChange={(e) => onChange({ ...value, effort: e.target.value })}>
              <option value="">{tr("既定（CLIの設定）", "Default (CLI setting)")}</option>
              {EFFORT_LEVELS.map((x) => (
                <option key={x} value={x}>
                  {x}
                </option>
              ))}
            </select>
          </Field>
        </>
      )}
    </>
  );
}
