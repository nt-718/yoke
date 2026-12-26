// CLI が自分で読み込む文脈（DEC-20261128-agent-only-knowledge）。エージェントの「読み込む文脈」と、設定の「エージェントなしで読み込む文脈」（DEC-20261212-agentless-repo-settings）で使う。
import { tr } from "../../shared/i18n";

export type CliContext = "selected" | "project" | "all";

/** CLIが自分で読み込む文脈（DEC-20261128-agent-only-knowledge）。新しいエージェントの既定は「リポジトリの設定も」（DEC-20261219-agents-behavior-knowledge-project） */
export const cliContexts = (): { value: string; label: string; hint: string }[] => [
  {
    value: "selected",
    label: tr("選んだものだけ", "Only what you select"),
    hint: tr("CLAUDE.md・個人とリポジトリの設定（スキル・プラグイン・hooks・許可）・MCPサーバー・auto memory を読み込みません。Claude Code に組み込みのスキルは残ります。コマンドの許可は「追加の引数」の --allowedTools で指定します", "Doesn't load CLAUDE.md, personal or repository settings (skills, plugins, hooks, permissions), MCP servers, or auto memory. Skills built into Claude Code remain. Allow commands with --allowedTools in Additional arguments"),
  },
  {
    value: "project",
    label: tr("リポジトリの設定も", "Repository settings too"),
    hint: tr("作業フォルダと親フォルダの CLAUDE.md・ルール、リポジトリの .claude の設定（許可・hooks を含む）とスキルを読み込みます。ホームの ~/.claude/CLAUDE.md とルールも親フォルダとして読まれます。個人のスキル・プラグイン・hooks・MCPサーバー・auto memory は読み込みません", "Loads CLAUDE.md and rules in the working folder and its parent folders, plus the repository's .claude settings (including permissions and hooks) and skills. ~/.claude/CLAUDE.md and its rules also load as a parent folder. Doesn't load personal skills, plugins, hooks, MCP servers, or auto memory"),
  },
  { value: "all", label: tr("すべて", "Everything"), hint: tr("yoke から起動しないときと同じです（個人の設定・CLAUDE.md・MCP・auto memory を読み込みます）", "Same as starting without yoke (loads personal settings, CLAUDE.md, MCP, and auto memory)") },
];

/** エージェントなしの起動の既定（DEC-20261212-agentless-repo-settings）。サーバーの既定と揃える */
export const AGENTLESS_CLI_CONTEXT_DEFAULT: CliContext = "project";

/** 設定の値を読む。未設定・知らない値は既定 */
export function parseCliContext(v: unknown, fallback: CliContext = AGENTLESS_CLI_CONTEXT_DEFAULT): CliContext {
  return v === "selected" || v === "project" || v === "all" ? v : fallback;
}

/**
 * 新しいエージェントの既定（DEC-20261219-agents-behavior-knowledge-project）。プロジェクトの決まりは、誰が担当しても効かせる。
 * 保存済みで項目のないエージェントは、これまでどおり「選んだものだけ」として扱う。
 */
export const NEW_AGENT_CLI_CONTEXT: CliContext = "project";

/** プロジェクトの CLAUDE.md・スキルを読まないエージェントか（選ぶ画面で知らせる）。Codex は絞れないので対象外 */
export function skipsProjectContext(config: { adapter?: string; cliContext?: string } | null | undefined): boolean {
  return !!config && config.adapter === "claude_code" && parseCliContext(config.cliContext, "selected") === "selected";
}

export const skipsProjectNote = () => tr("このエージェントは、プロジェクトの CLAUDE.md とスキルを読みません（エージェントの「読み込む文脈」で変えられます）", "This agent doesn't read the project's CLAUDE.md or skills (change it in the agent's Context to load)");
