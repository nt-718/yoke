// スマホの画面（DEC-20261224-phone-remote）の入口。Mac の yoke が mobile.html として配る。本体との通信は HTTP（http.ts）。
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../styles.css";
import "./mobile.css";
import { lang, useLang } from "../shared/i18n";
import { setTransport } from "../shared/ipc";
import { DEFAULT_PALETTE, OPACITY_DEFAULT } from "../shared/palette";
import { applyAppearanceToDocument, systemPrefersLight } from "../shared/theme";
import { httpTransport } from "./http";
import { MobileApp } from "./MobileApp";

setTransport(httpTransport);
document.documentElement.lang = lang();

// 明暗はスマホの設定に合わせる
const applyTheme = () => applyAppearanceToDocument({ mode: systemPrefersLight() ? "light" : "dark", palette: DEFAULT_PALETTE, transparency: { enabled: false, opacity: OPACITY_DEFAULT, blur: false } });
applyTheme();
window.matchMedia("(prefers-color-scheme: light)").addEventListener("change", applyTheme);

// キーボードが出ている間も、入力欄が画面の中に収まるように高さを合わせる（iOS は dvh がキーボードを数えない）
const vv = window.visualViewport;
const applyHeight = () => document.documentElement.style.setProperty("--mb-h", `${Math.round(vv?.height ?? window.innerHeight)}px`);
applyHeight();
vv?.addEventListener("resize", () => {
  applyHeight();
  window.scrollTo(0, 0);
});

function Root() {
  return <MobileApp key={useLang()} />;
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);
