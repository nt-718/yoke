import { useUi, type Route } from "./store";
import { GO_KEYS } from "../../shared/keymap";
import { tr } from "../../shared/i18n";
import { scrollToAttention } from "../../features/dashboard/Dashboard";
import * as WL from "../../features/workspace/layout";

/** ナビの項目に、その画面（またはその中のタブ・詳細）を開いているか */
const NAV_OF: Record<string, string> = { skills: "knowledge", tools: "knowledge", project: "projects", task: "projects", session: "workspace" };
export function inNav(nav: string, screen: string): boolean {
  return nav === (NAV_OF[screen] ?? screen);
}

// en：パレットでIMEを切り替えずに探せるよう、英語のキーワードも持つ
export const nav = (): { screen: Route["screen"]; label: string; icon: string; en: string }[] => [
  // 名前はワークスペースのページの名前（PAGE_LABEL）と同じ（DEC-20261213-consistent-terms）
  { screen: "dashboard", label: WL.PAGE_LABEL.dashboard, icon: "dashboard", en: "dashboard home" },
  { screen: "workspace", label: tr("ワークスペース", "Workspace"), icon: "workspace", en: "workspace tabs panes terminal" },
  { screen: "projects", label: WL.PAGE_LABEL.projects, icon: "folder", en: "projects repositories" },
  { screen: "usage", label: WL.PAGE_LABEL.usage, icon: "chart", en: "usage tokens cost" },
  // ルール・スキル・ツール・メモリ・プレイブックは1つの画面のタブ（DEC-20261129-ai-entry-and-library・DEC-20261202-tools-and-library・DEC-20261216-playbooks）。"skills"・"tools"・"playbooks" はその中のタブのルート
  { screen: "knowledge", label: WL.PAGE_LABEL.knowledge, icon: "book", en: "library rules skills tools memory playbooks knowledge" },
  { screen: "profiles", label: WL.PAGE_LABEL.profiles, icon: "brain", en: "agents profiles roles" },
  { screen: "automations", label: WL.PAGE_LABEL.automations, icon: "automation", en: "automations schedule cron triggers" },
  { screen: "settings", label: WL.PAGE_LABEL.settings, icon: "settings", en: "settings preferences config" },
];

export { ALL_PROJECTS as ALL } from "./store";

/** 対応待ち（任せたことの問い・承認・入力待ち）の一覧＝ホームの「決めていただくこと」へ移動する（受信箱は廃止。DEC-20261127-less-screen-duplication） */
export function openAttention() {
  useUi.getState().navigate({ screen: "dashboard" });
  scrollToAttention();
}

export const GO_KEY_OF: Record<string, string> = Object.fromEntries(Object.entries(GO_KEYS).map(([k, v]) => [v, k]));
