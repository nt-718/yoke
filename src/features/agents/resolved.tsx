// エージェント（プロファイル）・起動計画の「能力の解決」表。起動プレビューとプロファイルの検証で共通に使う。
import { labels, tr } from "../../shared/i18n";
import type { ReactNode } from "react";
import { Pill } from "../../shared/ui";
import { INTEGRATION_LABEL } from "../../shared/integration";

export const RESOLVED_LABEL: Record<string, string> = labels(() => ({
  // 計測の3つは、設定・エージェント・開始ダイアログの欄と同じ名前（DEC-20261213-consistent-terms）
  activityEvents: INTEGRATION_LABEL.activityEvents,
  contextUsage: INTEGRATION_LABEL.statusline,
  sessionTokenUsage: INTEGRATION_LABEL.telemetry,
  model: tr("モデル指定", "Model"),
  instructions: tr("役割の指示", "Role instructions"),
  knowledge: tr("知識", "Knowledge"),
  context: tr("読み込む文脈", "Context to load"),
  skills: tr("スキル", "Skills"),
  tools: tr("ツール", "Tools"),
}));

/**
 * スキル：Claude Code は起動時に --plugin-dir でそのセッションだけに読み込む（DEC-20261128-agent-skills-per-session）。
 * それができないCLI（Codex）は、CLIのスキルのフォルダへの配置で使えるようになる。
 * 「未適用」と表示すると設定の失敗に見えるため、その場合は「配置で利用」として別に示す（DEC-20261126-skill-usage-state）。
 */
export function ResolvedTable({ items, skillsNote }: { items: any[]; skillsNote?: ReactNode }) {
  return (
    <table className="tbl">
      <tbody>
        {items.map((r: any) => (
          <tr key={r.key}>
            <td>{RESOLVED_LABEL[r.key] ?? r.key}</td>
            <td>
              {r.key === "skills" ? (
                !r.requested ? (
                  <Pill>{tr("なし", "None")}</Pill>
                ) : r.applied ? (
                  <Pill tone="teal">{tr("起動時に読み込む", "Loaded at launch")}</Pill>
                ) : (
                  <Pill tone="info" title={tr("起動時には追加しません", "Not added at launch")}>{tr("配置で利用", "Via deployment")}</Pill>
                )
              ) : r.applied ? (
                <Pill tone="teal">{tr("適用", "Applied")}</Pill>
              ) : r.requested ? (
                <Pill tone="amber">{tr("未適用", "Not applied")}</Pill>
              ) : (
                <Pill>{tr("なし", "None")}</Pill>
              )}
            </td>
            <td className="dim small">
              {r.key === "skills" && r.requested && !r.applied ? (skillsNote ?? tr("配置済みのスキルが使われます", "Deployed skills are used")) : (r.reason ?? "")}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
