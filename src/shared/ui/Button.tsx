import { tr } from "../i18n";
import { useState, type ReactNode } from "react";
import { Icon } from "./Icon";
import { Spinner } from "./Spinner";

type BtnProps = {
  children?: ReactNode;
  onClick?: () => void | Promise<void>;
  variant?: "primary" | "secondary" | "ghost" | "danger" | "amber";
  size?: "sm" | "md";
  icon?: string;
  disabled?: boolean;
  title?: string;
  type?: "button" | "submit";
  busyLabel?: string;
};

/** 非同期のonClickを待ち、二重実行を防ぐボタン。
 * 端末風の見た目のため、文字のあるボタンにはアイコンを描かない（アイコンだけのボタンは描く）。 */
export function Button({ children, onClick, variant = "secondary", size = "md", icon, disabled, title, type = "button", busyLabel }: BtnProps) {
  const [busy, setBusy] = useState(false);
  return (
    <button
      type={type}
      title={title}
      aria-label={children == null ? title : undefined}
      className={`btn btn-${variant} btn-${size} ${children == null ? "btn-icon" : ""}`}
      disabled={disabled || busy}
      onClick={async () => {
        if (!onClick) return;
        setBusy(true);
        try {
          await onClick();
        } finally {
          setBusy(false);
        }
      }}
    >
      {icon && children == null && <Icon name={icon} size={size === "sm" ? 14 : 16} />}
      {busy && busyLabel ? busyLabel : children}
    </button>
  );
}

/** 入力欄の送信ボタン（丸に↑。DEC-20261130-rounded-chat-input）。非同期のonClickを待ち、二重実行を防ぐ */
export function SendButton({ onClick, disabled, title = tr("送信", "Send"), busyLabel = tr("送信中", "Sending") }: { onClick: () => void | Promise<void>; disabled?: boolean; title?: string; busyLabel?: string }) {
  const [busy, setBusy] = useState(false);
  return (
    <button
      type="button"
      className="send-btn"
      title={busy ? busyLabel : title}
      aria-label={busy ? busyLabel : title}
      disabled={disabled || busy}
      onClick={async () => {
        setBusy(true);
        try {
          await onClick();
        } finally {
          setBusy(false);
        }
      }}
    >
      {busy ? (
        <Spinner />
      ) : (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.4} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="M12 19V5M5.5 11.5 12 5l6.5 6.5" />
        </svg>
      )}
    </button>
  );
}

/** 送信ボタンの位置に出す中断（丸に■。DEC-20261212-merge-status-into-input）。応答中で入力が空のとき */
export function StopButton({ onClick, title, disabled }: { onClick: () => void | Promise<void>; title: string; disabled?: boolean }) {
  const [busy, setBusy] = useState(false);
  return (
    <button
      type="button"
      className="send-btn send-stop"
      title={title}
      aria-label={title}
      disabled={disabled || busy}
      onClick={async () => {
        setBusy(true);
        try {
          await onClick();
        } finally {
          setBusy(false);
        }
      }}
    >
      <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <rect x="1" y="1" width="10" height="10" rx="2" fill="currentColor" />
      </svg>
    </button>
  );
}

/** 入力欄の左下の「＋」（画像の添付など。DEC-20261130-rounded-chat-input） */
export function ComposerAddButton({ onClick, title }: { onClick: () => void; title: string }) {
  return (
    <button type="button" className="composer-add" title={title} aria-label={title} onClick={onClick}>
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" aria-hidden="true">
        <path d="M12 5v14M5 12h14" />
      </svg>
    </button>
  );
}
