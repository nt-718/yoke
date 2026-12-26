// ワークスペース以外のページ。メイン画面と、ワークスペースのペイン（DEC-20261203-pages-in-tabs）の両方で使う。
import type { Route } from "../shared/store";
import { Dashboard } from "../features/dashboard/Dashboard";
import { Projects, ProjectDetail } from "../features/projects/Projects";
import { TaskDetail } from "../features/projects/TaskDetail";
import { Usage } from "../features/usage/Usage";
import { Library, libraryTab } from "../features/library/Library";
import { Profiles } from "../features/profiles/Profiles";
import { Automations } from "../features/automations/Automations";
import { Settings } from "../features/settings/Settings";

/** ページを描く。ワークスペース（session を含む）は null（呼ぶ側で描く） */
export function renderPage(route: Route) {
  switch (route.screen) {
    case "dashboard":
      return <Dashboard />;
    case "projects":
      return <Projects />;
    case "project":
      return <ProjectDetail id={route.id!} />;
    case "task":
      return <TaskDetail id={route.id!} />;
    case "usage":
      return <Usage />;
    case "knowledge":
    case "skills":
    case "tools":
    case "playbooks":
      return <Library tab={libraryTab(route)} />;
    case "profiles":
      return <Profiles />;
    case "automations":
      return <Automations />;
    case "settings":
      return <Settings />;
    default:
      return null;
  }
}
