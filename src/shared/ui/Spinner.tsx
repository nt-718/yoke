import { useEffect, useState } from "react";

const SPINNER_FRAMES = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏";

/** 端末風のスピナー（点字の回転）。動きを減らす設定では止める。 */
export function Spinner() {
  const [i, setI] = useState(0);
  useEffect(() => {
    if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;
    const t = setInterval(() => setI((n) => (n + 1) % SPINNER_FRAMES.length), 80);
    return () => clearInterval(t);
  }, []);
  return (
    <span className="spinner" aria-hidden="true">
      {SPINNER_FRAMES[i]}
    </span>
  );
}
