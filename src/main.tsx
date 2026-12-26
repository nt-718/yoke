import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@xterm/xterm/css/xterm.css";
import "./styles.css";
import { App } from "./app/App";
import { DetachedApp } from "./app/DetachedApp";
import { currentWindowId } from "./features/workspace/windows";
import { lang, useLang } from "./shared/i18n";
import { applyAppearanceToDocument, readCachedAppearance } from "./shared/theme/theme";

// 前回の配色・デザイン・背景透過を描画前に当てる（設定の読込を待つ間に既定の見た目で一瞬表示しない。DEC-20261127-light-and-system-theme・DEC-20261128-color-themes-and-transparency）
applyAppearanceToDocument(readCachedAppearance());
document.documentElement.lang = lang();

/** 言語を切り替えたら画面全体を作り直す（本体から受け取った文言も新しい言語で取り直す。DEC-20261130-english-support） */
function Root() {
  const lang = useLang();
  // タブの別ウィンドウ（DEC-20261218-tab-windows）は ?window=<id> で開く。タブとペインだけの画面を出す
  const windowId = currentWindowId();
  return windowId ? <DetachedApp key={lang} windowId={windowId} /> : <App key={lang} />;
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);
