export type Screen =
  | "dashboard"
  | "workspace"
  | "projects"
  | "project"
  | "task"
  | "session"
  | "usage"
  | "knowledge"
  | "skills"
  | "tools"
  | "playbooks"
  | "profiles"
  | "automations"
  | "settings";

export interface Route {
  /** "session" はワークスペースで開く指示（ルートとしては "workspace" に置き換わる） */
  screen: Screen;
  id?: string;
}
