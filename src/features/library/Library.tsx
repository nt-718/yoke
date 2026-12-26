// ライブラリ（ルール・スキル・ツール・メモリ・プレイブック。DEC-20261129-ai-entry-and-library・DEC-20261202-tools-and-library・DEC-20261216-playbooks）：エージェントに持たせるものと、作業の進め方の型を
// 1つの画面のタブにまとめる。タブは画面のルート（knowledge＋id＝rule／memory、skills、tools、playbooks）に対応させ、戻る／進む・g r／g s／g t／g m／g b・
// エージェント画面からのリンクがそのまま使える。一覧・編集・下書きの保持は元の画面のまま。
import { useDrafts } from "../../shared/drafts";
import { useUi, type Route } from "../../app/navigation/store";
import { Pill, Tabs } from "../../shared/ui";
import { groupOf, Knowledge } from "./knowledge/Knowledge";
import { Skills } from "./skills/Skills";
import { Tools } from "./tools/Tools";
import { Playbooks } from "./playbooks/Playbooks";
import { tr } from "../../shared/i18n";

export type LibraryTab = "rule" | "skill" | "tool" | "memory" | "playbook";

const libraryTabs = (): { id: LibraryTab; label: string; route: Route }[] => [
  { id: "rule", label: tr("ルール", "Rules"), route: { screen: "knowledge", id: "rule" } },
  { id: "skill", label: tr("スキル", "Skills"), route: { screen: "skills" } },
  { id: "tool", label: tr("ツール", "Tools"), route: { screen: "tools" } },
  { id: "memory", label: tr("メモリ", "Memory"), route: { screen: "knowledge", id: "memory" } },
  { id: "playbook", label: tr("プレイブック", "Playbooks"), route: { screen: "playbooks" } },
];

// タブを移るとペインの中身（タブの部品も）が作り直されるので、フォーカスがあったペインと移り先を覚えておく
let refocus: { pane: Element; tab: LibraryTab } | null = null;

/** ルート → タブ（knowledge だけならルール） */
export function libraryTab(r: Route): LibraryTab {
  return r.screen === "skills" ? "skill" : r.screen === "tools" ? "tool" : r.screen === "playbooks" ? "playbook" : r.id === "memory" ? "memory" : "rule";
}

export function Library({ tab }: { tab: LibraryTab }) {
  const navigate = useUi((s) => s.navigate);
  const dirty = useDrafts((s) =>
    Object.values(s.drafts)
      .map((d) => (d.screen === "skills" ? "skill" : d.screen === "tools" ? "tool" : d.screen === "playbooks" ? "playbook" : d.screen === "knowledge" ? groupOf(d.value?.kind ?? "") : ""))
      .join(","),
  ).split(",");
  const tabs = (
    <Tabs<LibraryTab>
      value={tab}
      onChange={(v) => {
        const focused = document.activeElement;
        const pane = focused?.getAttribute("role") === "tab" ? focused.closest("[data-pane-id]") : null;
        refocus = pane ? { pane, tab: v } : null;
        navigate(libraryTabs().find((t) => t.id === v)!.route);
      }}
      tabs={libraryTabs().map((t) => ({
        id: t.id,
        label: (
          <span
            data-library-tab
            ref={(el) => {
              const button = el?.closest<HTMLElement>('[role="tab"]');
              if (!button || t.id !== tab || refocus?.tab !== tab || button.closest("[data-pane-id]") !== refocus.pane) return;
              refocus = null;
              button.focus();
            }}
          >
            {t.label} {dirty.includes(t.id) && <Pill tone="amber">{tr("未保存", "Unsaved")}</Pill>}
          </span>
        ),
      }))}
    />
  );
  return (
    <>
      <h1 className="sr-only">{tr("ライブラリ", "Library")}</h1>
      {tab === "skill" ? <Skills head={tabs} /> : tab === "tool" ? <Tools head={tabs} /> : tab === "playbook" ? <Playbooks head={tabs} /> : <Knowledge key={tab} group={tab} head={tabs} />}
    </>
  );
}
