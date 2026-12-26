// 起動確認の「知識」：層（共通・プロジェクト・タスク・エージェント）ごとに並べる（DEC-20261205-layered-knowledge）
import { tr } from "../../shared/i18n";

export type PlannedKnowledge = { id: string; title: string; revision: number; layer?: string; delivery?: string };

export function layerLabel(layer: string | undefined): string {
  switch (layer) {
    case "common":
      return tr("共通", "Common");
    case "project":
      return tr("プロジェクト", "Project");
    case "task":
      return tr("タスク", "Task");
    default:
      return tr("エージェント", "Agent");
  }
}

/** 「共通: A、B ／ プロジェクト: C（必要なとき）」 */
export function knowledgeSummary(list: PlannedKnowledge[]): string {
  const order = ["common", "project", "task", "agent"];
  const groups = new Map<string, string[]>();
  for (const k of list) {
    const layer = k.layer ?? "agent";
    const name = `${k.title} r${k.revision}${k.delivery === "on_demand" ? tr("（必要なとき）", " (when needed)") : ""}`;
    groups.set(layer, [...(groups.get(layer) ?? []), name]);
  }
  return order
    .filter((l) => groups.has(l))
    .map((l) => `${layerLabel(l)}: ${groups.get(l)!.join(tr("、", ", "))}`)
    .join(tr(" ／ ", " / "));
}
