// 最後に開いていた画面（DEC-20261128-stress-free-usability）。再起動・再読込でダッシュボードに戻さず、同じ画面から続けられるようにする。
// 表示の好みなので、この端末の localStorage に画面の種類だけを置く（本文や ID は置かない）。
import type { Route, Screen } from "./store";

const KEY = "yoke.ui.lastScreen";
const TOP: Screen[] = ["dashboard", "workspace", "projects", "usage", "knowledge", "skills", "tools", "playbooks", "profiles", "automations", "settings"];

/** 復元してよい画面。個別のプロジェクト・タスクは消えている場合があるので一覧へ、セッションはワークスペースへ寄せる */
export function restorableRoute(r: Route | null | undefined): Route {
  if (!r) return { screen: "dashboard" };
  if (r.screen === "project" || r.screen === "task") return { screen: "projects" };
  if (r.screen === "session") return { screen: "workspace" };
  return TOP.includes(r.screen) ? { screen: r.screen } : { screen: "dashboard" };
}

export function readLastRoute(): Route {
  try {
    const v = localStorage.getItem(KEY);
    return restorableRoute(v ? ({ screen: v } as Route) : null);
  } catch {
    return { screen: "dashboard" };
  }
}

export function writeLastRoute(r: Route) {
  try {
    // タブの別ウィンドウ（DEC-20261218-tab-windows）の画面は、メインの「前回の画面」にしない
    if (new URLSearchParams(window.location.search).has("window")) return;
    localStorage.setItem(KEY, restorableRoute(r).screen);
  } catch {
    /* 保存できなくても画面は変える */
  }
}
