import { tr } from "../i18n";
import { useEffect, type ReactNode } from "react";
import { isImeComposing } from "../ime";
import { Icon } from "./Icon";

export function Modal({ title, children, onClose, footer, wide }: { title: string; children: ReactNode; onClose: () => void; footer?: ReactNode; wide?: boolean }) {
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      // 変換中の Esc は変換の取り消し。ダイアログを閉じて入力を失わせない（DEC-20261128-stress-free-usability）
      if (e.key === "Escape" && !isImeComposing(e)) onClose();
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [onClose]);
  return (
    <div className="modal-back" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className={`modal ${wide ? "modal-wide" : ""}`} role="dialog" aria-modal="true" aria-label={title}>
        <header className="modal-head">
          <h2>{title}</h2>
          <button className="iconbtn" onClick={onClose} aria-label={tr("閉じる", "Close")}>
            <Icon name="close" />
          </button>
        </header>
        <div className="modal-body">{children}</div>
        {footer && <footer className="modal-foot">{footer}</footer>}
      </div>
    </div>
  );
}
