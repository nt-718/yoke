// 共通UI部品。色だけで意味を伝えず、ラベルとアイコンを併用する。
import { labels, tr } from "./i18n";
import { Children, createContext, isValidElement, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { call, errorMessage, IpcError } from "./ipc";
import { fmtNum, QUALITY } from "./format";
import { frontMatterRows, splitFrontMatter } from "./frontMatter";
import { useDragRegion, useUi } from "./store";
import { isImeComposing } from "./ime";
import { remarkFoldSections } from "./mdFold";
import { cycleIndex } from "./hints";

/** アイコンは等幅の記号で描く（端末風の見た目。DEC-20261126-terminal-style-ui）。名前→記号の対応。 */
const GLYPHS: Record<string, string> = {
  dashboard: "▦",
  folder: "▸",
  chart: "▄",
  memory: "≡",
  skill: "◆",
  profile: "≡",
  automation: "◷",
  settings: "*",
  terminal: "$",
  bell: "!",
  branch: "±",
  fork: "⑂",
  plus: "+",
  stop: "■",
  alert: "!",
  check: "✓",
  refresh: "↻",
  external: "↗",
  search: "/",
  close: "×",
  back: "←",
  forward: "→",
  play: "▶",
  file: "≡",
  history: "↺",
  eye: "◉",
  workspace: "▦",
  "split-row": "◫",
  "split-col": "⊟",
  maximize: "⤢",
  minimize: "⤡",
  code: "✎",
  sidebar: "▐",
  chevron: "▾",
  jump: "»",
  more: "⋯",
  copy: "⧉",
  comment: "❝",
};

/** サイドメニューの画面アイコン（DEC-20261127-side-menu-icons：ユーザーの好みで、ここだけ線画のSVGに戻す）。パスは DEC-20261126-terminal-style-ui 以前のもの */
const NAV_ICONS: Record<string, string> = {
  dashboard: "M3 3h8v8H3zM13 3h8v5h-8zM13 10h8v11h-8zM3 13h8v8H3z",
  workspace: "M3 5h18v14H3zM3 9h18M11 9v10",
  folder: "M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  chart: "M4 20V10M10 20V4M16 20v-7M22 20H2",
  // ライブラリ＝開いた本、エージェント＝脳
  book: "M3 5h5a4 4 0 0 1 4 4v11a3 3 0 0 0-3-3H3zM21 5h-5a4 4 0 0 0-4 4v11a3 3 0 0 1 3-3h6z",
  brain:
    "M12 5a3 3 0 0 0-5 1 3 3 0 0 0-2.5 5 3 3 0 0 0 .5 5.5 3 3 0 0 0 3.5 3.5 3 3 0 0 0 3.5-1M12 5a3 3 0 0 1 5 1 3 3 0 0 1 2.5 5 3 3 0 0 1-.5 5.5 3 3 0 0 1-3.5 3.5 3 3 0 0 1-3.5-1M12 5v14M4.5 11a3 3 0 0 0 4 1.5M19.5 11a3 3 0 0 1-4 1.5",
  skill: "M14 4a2 2 0 1 1 4 0v2h2a2 2 0 0 1 2 2v3h-2a2 2 0 1 0 0 4h2v3a2 2 0 0 1-2 2h-3v-2a2 2 0 1 0-4 0v2H6a2 2 0 0 1-2-2v-4h2a2 2 0 1 0 0-4H4V8a2 2 0 0 1 2-2h8z",
  automation: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2",
  settings:
    "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19 12a7 7 0 0 0-.1-1.2l2-1.6-2-3.4-2.4 1a7 7 0 0 0-2-1.2L14 3h-4l-.5 2.6a7 7 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6A7 7 0 0 0 5 12a7 7 0 0 0 .1 1.2l-2 1.6 2 3.4 2.4-1a7 7 0 0 0 2 1.2L10 21h4l.5-2.6a7 7 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6A7 7 0 0 0 19 12z",
  sidebar: "M3 5h18v14H3zM9 5v14",
  "panel-right": "M3 5h18v14H3zM15 5v14",
  // ワークスペースの表示（タブ／一覧：自動・横・縦）
  "layout-tab": "M3 5h18v14H3zM3 9h18M9 5v4",
  "layout-auto": "M3 5h18v14H3zM12 5v14M3 12h18",
  "layout-row": "M3 5h18v14H3zM9 5v14M15 5v14",
  "layout-col": "M3 5h18v14H3zM3 9.7h18M3 14.3h18",
};

export function NavIcon({ name, size = 16, filledSide }: { name: string; size?: number; filledSide?: boolean }) {
  return (
    <svg className="nav-icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {filledSide && <rect x={name === "panel-right" ? 15 : 3} y="5" width="6" height="14" fill="currentColor" stroke="none" />}
      <path d={NAV_ICONS[name] ?? ""} />
    </svg>
  );
}

/**
 * 線画のアイコン（DEC-20261212-merge-status-into-input）。文字のボタンを置き換えるもので、記号（GLYPHS）では形が伝わりにくいものだけ。
 * chat＝吹き出し、term＝CLI の端末（見出しの「$」＝横にシェルを開く、とは別の形）、fetch・pull・push＝Git の取得・取り込み・送信
 */
const LINE_ICONS: Record<string, string> = {
  chat: "M4 5h16v11H9l-5 4z",
  term: "M3 4h18v16H3zM7 9l3 3-3 3M12 15h5",
  fetch: "M7 18a4.5 4.5 0 0 1-.6-8.96A6 6 0 0 1 18 8.5a4 4 0 0 1-.5 9.5M12 11v8M9 16l3 3 3-3",
  pull: "M12 4v12M7 11l5 5 5-5M5 20h14",
  push: "M12 20V8M7 13l5-5 5 5M5 4h14",
  // ブラウザで開く＝地球、Finder で見せる＝フォルダ、原文＝</>
  globe: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9s1.3-6.4 3.8-9z",
  finder: "M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  source: "M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16",
  // サイドメニューの動いているものの数（DEC-20261212-background-work-wording）：サブエージェント＝人、バックグラウンド＝回る矢印
  subagent: "M12 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0",
  background: "M20 12a8 8 0 1 1-2.34-5.66M20 4v4h-4",
  // チャットのブックマーク（DEC-20261218-chat-bookmarks）。付いているときは CSS で塗る
  bookmark: "M6 3h12v18l-6-4-6 4z",
  // チャットの発言の操作（DEC-20261223-message-action-bar）。記号の copy・fork・check はほかの画面で使うので、名前を分ける
  "copy-line": "M9.5 8h9a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 8 18.5v-9A1.5 1.5 0 0 1 9.5 8zM16 8V5.5A1.5 1.5 0 0 0 14.5 4h-9A1.5 1.5 0 0 0 4 5.5v9A1.5 1.5 0 0 0 5.5 16H8",
  "fork-line": "M7 3.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM17 3.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM12 16.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM7 7.5V9a3 3 0 0 0 3 3h4a3 3 0 0 0 3-3V7.5M12 12v4.5",
  "check-line": "M5 13l4.5 4.5L19 7",
};

export function Icon({ name, size = 16, className }: { name: string; size?: number; className?: string }) {
  if (LINE_ICONS[name]) {
    const px = size >= 16 ? 15 : Math.max(12, size);
    return (
      <svg className={`icon icon-line icon-${name} ${className ?? ""}`} width={px} height={px} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d={LINE_ICONS[name]} />
      </svg>
    );
  }
  // 16px（既定）は本文と同じ大きさ、それより小さい指定は少し小さく描く
  const fontSize = size >= 16 ? undefined : `${Math.max(11, Math.round(size * 0.9))}px`;
  return (
    <span className={`icon icon-${name} ${className ?? ""}`} style={fontSize ? { fontSize } : undefined} aria-hidden="true">
      {GLYPHS[name] ?? "·"}
    </span>
  );
}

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
/**
 * ページの見出し行の置き場所（DEC-20261204-single-header-row）。ペインで描くページは、見出し行をペインの見出し行へ描いて1行にまとめる。
 * undefined はペインの外（自分で行を描く）、null は置き場所の準備中（何も描かない）。
 */
export const PageHeadSlot = createContext<HTMLElement | null | undefined>(undefined);

/** 画面の見出し行（ボタン・絞り込み）。タイトルバーを隠しているときは空いた部分でウィンドウを動かせる（DEC-20261128-hide-window-buttons） */
export function PageHead({ children }: { children: ReactNode }) {
  const slot = useContext(PageHeadSlot);
  const drag = useDragRegion();
  if (slot !== undefined) return slot ? createPortal(children, slot) : null;
  return (
    <div className="page-head" {...drag}>
      {children}
    </div>
  );
}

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

export function Pill({ tone = "muted", children, title }: { tone?: string; children: ReactNode; title?: string }) {
  return (
    <span className={`pill pill-${tone}`} title={title}>
      {children}
    </span>
  );
}

/** live：いま動いている（脈打つ）。DEC-20261202-live-activity-in-overview */
export function StatusDot({ tone, live }: { tone: string; live?: boolean }) {
  return <span className={`dot dot-${tone}${live ? " dot-live" : ""}`} aria-hidden="true" />;
}

/** ブランチ名をシェルのプロンプト風に示す（git:(branch)）。 */
export function Branch({ children }: { children: ReactNode }) {
  return (
    <span className="git-branch">
      <span className="git-branch-mark">git:(</span>
      {children}
      <span className="git-branch-mark">)</span>
    </span>
  );
}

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

export function Card({ title, actions, children, className }: { title?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`card ${className ?? ""}`}>
      {(title || actions) && (
        <header className="card-head">
          <h3>{title}</h3>
          {actions && <div className="card-actions">{actions}</div>}
        </header>
      )}
      <div className="card-body">{children}</div>
    </section>
  );
}

export function Empty({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="empty">
      <div className="empty-title">{title}</div>
      {children && <div className="empty-text">{children}</div>}
      {action && <div className="empty-action">{action}</div>}
    </div>
  );
}

const ERROR_HINT: Record<string, string> = labels(() => ({
  CONFLICT: tr("他の操作と競合しました。最新の内容を確認してください。", "This conflicts with another change. Check the latest content."),
  UNSUPPORTED: tr("この環境・CLIでは対応していません。", "Not supported in this environment or CLI."),
  AUTH_REQUIRED: tr("CLI側で認証が必要です。該当ターミナルで操作してください。", "The CLI needs authentication. Complete it in that terminal."),
  NOT_FOUND: tr("対象が見つかりません。", "The target was not found."),
  VALIDATION: tr("入力内容を確認してください。", "Check what you entered."),
  PROCESS_FAILED: tr("プロセスの起動・操作に失敗しました。", "Failed to start or control the process."),
  IO: tr("ファイル操作に失敗しました。", "A file operation failed."),
  INTERNAL: tr("内部エラーが発生しました。", "An internal error occurred."),
}));

export function ErrorBox({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  if (!error) return null;
  const code = error instanceof IpcError ? error.code : "INTERNAL";
  return (
    <div className="errorbox" role="alert">
      <Icon name="alert" />
      <div>
        <div className="errorbox-msg">{errorMessage(error)}</div>
        <div className="errorbox-hint">
          {ERROR_HINT[code]} {error instanceof IpcError && error.error.detailId ? tr(`（詳細ID: ${error.error.detailId}）`, `(Detail ID: ${error.error.detailId})`) : ""}
        </div>
      </div>
      {onRetry && (
        <Button size="sm" onClick={onRetry} icon="refresh">
          {tr("再試行", "Retry")}
        </Button>
      )}
    </div>
  );
}

/** 読込中表示。長引いたら「時間がかかっています」と出し、無限スケルトンにしない。 */
export function Loading({ label = tr("読み込み中", "Loading") }: { label?: string }) {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setSlow(true), 4000);
    return () => clearTimeout(t);
  }, []);
  return (
    <div className="loading">
      <Spinner /> {slow ? tr(`${label}（時間がかかっています）`, `${label} (taking longer than usual)`) : label}
    </div>
  );
}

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

/**
 * hint は補足（ラベルのツールチップ）。note は今の状態を示す短い表示（欄の下）。説明の文は画面に並べない（DEC-20261130-wording-and-visuals）。
 * group：チェックの一覧など、入力が複数ある欄（<label> で包むと、見出しを押したときに先頭の項目が切り替わるため）
 */
export function Field({ label, children, hint, note, group }: { label: string; children: ReactNode; hint?: string; note?: ReactNode; group?: boolean }) {
  const body = (
    <>
      <span className="field-label">
        {hint ? <Hint text={hint}>{label}</Hint> : label}
      </span>
      {children}
      {note && <span className="field-hint">{note}</span>}
    </>
  );
  return group ? (
    <div className="field" role="group" aria-label={label}>
      {body}
    </div>
  ) : (
    <label className="field">{body}</label>
  );
}

/** 補足のある言葉。点線の下線で示し、ホバーで出す */
export function Hint({ text, children }: { text: string; children: ReactNode }) {
  return (
    <span className="has-hint" title={text}>
      {children}
    </span>
  );
}

export function Tabs<T extends string>({ tabs, value, onChange }: { tabs: { id: T; label: ReactNode }[]; value: T; onChange: (v: T) => void }) {
  // タブの上で ← → で前／次、Home End で先頭／末尾（DEC-20261206-keyboard-only-operation。どこからでも ⌥⌘[ ⌥⌘] でも動く）
  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return;
    const i = tabs.findIndex((t) => t.id === value);
    const n = e.key === "ArrowRight" ? cycleIndex(tabs.length, i, 1) : e.key === "ArrowLeft" ? cycleIndex(tabs.length, i, -1) : e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : -1;
    if (n < 0 || !tabs[n]) return;
    e.preventDefault();
    onChange(tabs[n].id);
    (e.currentTarget.children[n] as HTMLElement | undefined)?.focus();
  };
  return (
    <div className="tabs" role="tablist" onKeyDown={onKeyDown}>
      {tabs.map((t) => (
        <button key={t.id} role="tab" aria-selected={value === t.id} className={`tab ${value === t.id ? "tab-on" : ""}`} onClick={() => onChange(t.id)}>
          {t.label}
        </button>
      ))}
    </div>
  );
}

/** メトリクスカード。value/unit/quality/source/scope/observedAt/coverage/statusを表示する。 */
export function MetricCard({ label, metric, format, sub, onClick, actionLabel }: { label: string; metric: any; format: (v: number | null) => string; sub?: ReactNode; onClick?: () => void; actionLabel?: string }) {
  const status: string = metric?.status ?? "unavailable";
  const statusLabel: Record<string, string> = { available: "", partial: tr("部分計測", "Partial"), unavailable: tr("未取得", "Not available"), stale: tr("古い値", "Stale") };
  // 計測の範囲（"complete" / "partial" はRust側の定数。それ以外は日本語の説明がそのまま来る）
  const coverage: string = ({ complete: tr("すべて", "Complete"), partial: tr("一部", "Partial") } as Record<string, string>)[metric?.coverage] ?? metric?.coverage ?? "";
  const tip = metric
    ? tr(`取得元: ${metric.source}\n範囲: ${metric.scope}\n計測: ${coverage}\n品質: ${QUALITY[metric.quality] ?? metric.quality}${(metric.notes ?? []).length ? "\n" + metric.notes.join("\n") : ""}`, `Source: ${metric.source}\nScope: ${metric.scope}\nCoverage: ${coverage}\nQuality: ${QUALITY[metric.quality] ?? metric.quality}${(metric.notes ?? []).length ? "\n" + metric.notes.join("\n") : ""}`)
    : tr("未取得", "Not available");
  const clickable = onClick
    ? {
        role: "button" as const,
        tabIndex: 0,
        onClick,
        onKeyDown: (e: React.KeyboardEvent) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            onClick();
          }
        },
        "aria-label": actionLabel ? tr(`${label}：${actionLabel}`, `${label}: ${actionLabel}`) : label,
      }
    : {};
  return (
    <div className={`metric metric-${status} ${onClick ? "metric-click" : ""}`} title={actionLabel ? `${actionLabel}\n\n${tip}` : tip} {...clickable}>
      <div className="metric-label">
        {label}
        {statusLabel[status] && !(status === "unavailable" && (metric?.value === null || metric?.value === undefined)) && (
          <Pill tone={status === "partial" ? "amber" : "muted"}>{statusLabel[status]}</Pill>
        )}
      </div>
      <div className="metric-value">{metric?.value === null || metric?.value === undefined ? <span className="unknown">{tr("未取得", "Not available")}</span> : format(metric.value)}</div>
      <div className="metric-sub">
        {sub}
        {onClick && <span className="metric-action" aria-hidden="true">›</span>}
      </div>
    </div>
  );
}

/** GFM（表・取り消し線・タスクリスト・URLの自動リンク）。CommonMarkだけでは表が段落になる */
const MD_PLUGINS = [remarkGfm];
const MD_FOLD_PLUGINS = [remarkGfm, remarkFoldSections];

/** たたんだ節を開く合図（⌘F で隠れた中の一致に移るとき。値が変わったら開く） */
const FoldReveal = createContext(0);

/** 見出しごとにたためる節（DEC-20261205-collapsible-replies）。見出しの左の ▾／▸ で開け閉めする（見出しの文字は押しても閉じない：選んでコメントできるように） */
function Fold({ children }: { children?: ReactNode }) {
  const reveal = useContext(FoldReveal);
  const [open, setOpen] = useState(true);
  const seen = useRef(reveal);
  useEffect(() => {
    if (seen.current === reveal) return;
    seen.current = reveal;
    setOpen(true);
  }, [reveal]);
  const kids = Children.toArray(children);
  const headAt = kids.findIndex((k) => isValidElement(k));
  const head = headAt >= 0 ? kids[headAt] : null;
  const rest = kids.filter((_, i) => i !== headAt);
  return (
    <details className="md-fold" open={open} onToggle={(e) => setOpen((e.currentTarget as HTMLDetailsElement).open)}>
      <summary className="md-fold-head" tabIndex={-1} onClick={(e) => e.preventDefault()}>
        <button type="button" className="md-fold-btn" aria-expanded={open} aria-label={open ? tr("この見出しの中をたたむ", "Collapse this section") : tr("この見出しの中を開く", "Expand this section")} title={open ? tr("たたむ", "Collapse") : tr("開く", "Expand")} onClick={() => setOpen(!open)} />
        {head}
      </summary>
      {rest}
    </details>
  );
}

/**
 * コードのコピー（DEC-20261205-copy-chat-code）。枠（.code-wrap）のホバー・フォーカスで右上に出す。
 * 記号は CSS で描き、本文の文字に混ぜない（⌘F の検索・コメントの選択・選んでコピーした文に入らないように）。
 */
export function CopyButton({ text, label, action }: { text: () => string; label?: string; action?: boolean }) {
  const toast = useUi((s) => s.toast);
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (!done) return;
    const t = setTimeout(() => setDone(false), 1500);
    return () => clearTimeout(t);
  }, [done]);
  const name = done ? tr("コピーしました", "Copied") : (label ?? tr("コピー", "Copy"));
  return (
    <button
      type="button"
      className={`${action ? "iconbtn msg-act" : "code-copy"}${done ? " done" : ""}`}
      aria-label={name}
      title={name}
      onClick={(e) => {
        e.stopPropagation();
        navigator.clipboard.writeText(text()).then(
          () => setDone(true),
          () => toast("error", tr("クリップボードへコピーできませんでした", "Couldn't copy to the clipboard")),
        );
      }}
    >
      {action && <Icon name={done ? "check-line" : "copy-line"} size={14} />}
    </button>
  );
}

/** Markdown のコードブロック（コピーのボタン付き）。offset があれば原文の行を付ける（DEC-20261204-markdown-comments） */
function CodeBlock({ node, offset, ...props }: any) {
  const ref = useRef<HTMLPreElement>(null);
  return (
    <div className="code-wrap">
      <pre ref={ref} {...props} {...(offset === undefined ? {} : lineAttrs(node, offset))} />
      <CopyButton text={() => (ref.current?.textContent ?? "").replace(/\n$/, "")} label={tr("コードをコピー", "Copy code")} />
    </div>
  );
}

const MD_COMPONENTS: Components = {
  pre: (props) => <CodeBlock {...props} />,
  a: ({ href, children }) => (
    <a
      href="#"
      onClick={(e) => {
        e.preventDefault();
        if (href && /^https?:\/\//.test(href)) call("open_external", { url: href }).catch(() => {});
      }}
      title={href}
    >
      {children}
    </a>
  ),
  img: ({ alt }) => <span className="md-img">{tr(<>[画像: {alt}]</>, <>[Image: {alt}]</>)}</span>,
  // 幅の広い表はペインの中で横にスクロールする（ペイン全体を広げない）
  table: ({ children }) => (
    <div className="md-table">
      <table>{children}</table>
    </div>
  ),
  // タスクリストのチェックボックスは表示だけ
  input: ({ type, checked }) => (type === "checkbox" ? <input type="checkbox" checked={!!checked} disabled readOnly /> : null),
};

/** 原文の行の属性（react-markdown が渡す node.position。1始まり） */
function lineAttrs(node: any, offset: number): Record<string, number> {
  const p = node?.position;
  return p ? { "data-l0": p.start.line + offset, "data-l1": p.end.line + offset } : {};
}

/** ブロックの要素に原文の行を付ける（選んだ文字から行を割り出す。DEC-20261204-markdown-comments） */
function linedComponents(offset: number): Components {
  const lined =
    (Tag: string) =>
    ({ node, ...props }: any) => {
      const T = Tag as any;
      return <T {...props} {...lineAttrs(node, offset)} />;
    };
  const out: Record<string, unknown> = {};
  for (const t of ["p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "tr", "td", "th"]) out[t] = lined(t);
  out.pre = (props: any) => <CodeBlock {...props} offset={offset} />;
  out.table = ({ node, children }: any) => (
    <div className="md-table" {...lineAttrs(node, offset)}>
      <table>{children}</table>
    </div>
  );
  return out as Components;
}

function safeDecode(s: string): string {
  try {
    return decodeURI(s);
  } catch {
    return s;
  }
}

/** コード・リンクの文字列をアプリ内の対象（ファイル等）として開く指定。test が真のものだけクリックできる */
export interface CodeLink {
  test: (text: string) => boolean;
  open: (text: string, e: React.MouseEvent | React.KeyboardEvent) => void;
  title?: string;
  /** 開ける対象か（ファイルが実在するか）。あれば、真のものだけをリンクにする（DEC-20261128-link-only-existing-files） */
  check?: (text: string) => Promise<boolean>;
  /** check が偽のときの説明 */
  missingTitle?: string;
}

/** check があれば結果を待ってからリンクにする。見つからないものは普通のコード・文字として出す（DEC-20261128-link-only-existing-files） */
function LinkIfExists({ codeLink, target, children }: { codeLink: CodeLink; target: string; children: (linked: boolean, title?: string) => ReactNode }) {
  const [ok, setOk] = useState<boolean | null>(codeLink.check ? null : true);
  useEffect(() => {
    if (!codeLink.check) return;
    let alive = true;
    codeLink
      .check(target)
      .then((v) => alive && setOk(v))
      .catch(() => alive && setOk(true));
    return () => {
      alive = false;
    };
  }, [codeLink, target]);
  return <>{children(ok === true, ok === false ? codeLink.missingTitle : undefined)}</>;
}

/**
 * 安全なMarkdown表示（HTMLは解釈しない。リンクはhttp(s)のみ外部ブラウザで開く）。
 * codeLink を渡すと、1行のインラインコードと http(s) 以外のリンクのうち test が真のものをクリックで開ける（チャットのファイル参照。DEC-20261127-open-chat-file-refs）。
 */
export function Markdown({ text, codeLink, onAnchor, renderImage, sourceLines, foldHeadings, revealKey }: { text: string; codeLink?: CodeLink; /** 文書の中の見出しへのリンク（#…） */ onAnchor?: (id: string) => void; /** 画像の表示（省略は代わりの文字だけ） */ renderImage?: (src: string, alt: string) => ReactNode; /** 段落などのブロックに原文の行（data-l0・data-l1）を付ける。値は text の前にある行の数（コメント。DEC-20261204-markdown-comments） */ sourceLines?: number; /** 見出しごとにたためるようにする（チャットの返答。DEC-20261205-collapsible-replies） */ foldHeadings?: boolean; /** 変わったら、たたんだ節をすべて開く（⌘F の一致へ移るとき） */ revealKey?: number }) {
  const anchorRef = useRef(onAnchor);
  anchorRef.current = onAnchor;
  const components = useMemo<Components>(() => {
    const img: Components["img"] = renderImage ? ({ src, alt }) => <>{renderImage(safeDecode(typeof src === "string" ? src : ""), alt ?? "")}</> : MD_COMPONENTS.img;
    const base: Components = { ...MD_COMPONENTS, img, ...(sourceLines === undefined ? {} : linedComponents(sourceLines)), ...(foldHeadings ? { details: Fold as Components["details"] } : {}) };
    if (!codeLink) return base;
    const linkProps = (target: string) => ({
      role: "link",
      tabIndex: 0,
      title: codeLink.title ?? target,
      onClick: (e: React.MouseEvent) => {
        e.preventDefault();
        codeLink.open(target, e);
      },
      onKeyDown: (e: React.KeyboardEvent) => {
        if (e.key === "Enter") {
          e.preventDefault();
          codeLink.open(target, e);
        }
      },
    });
    return {
      ...base,
      code: ({ className, children }) => {
        const t = typeof children === "string" ? children : Array.isArray(children) && children.every((c) => typeof c === "string") ? children.join("") : null;
        if (!className && t !== null && !t.includes("\n") && codeLink.test(t)) {
          return (
            <LinkIfExists codeLink={codeLink} target={t}>
              {(linked, title) =>
                linked ? (
                  <code className="code-link" {...linkProps(t)}>
                    {children}
                  </code>
                ) : (
                  <code title={title}>{children}</code>
                )
              }
            </LinkIfExists>
          );
        }
        return <code className={className}>{children}</code>;
      },
      a: ({ href, children }) => {
        const target = href ? safeDecode(href) : "";
        if (target.startsWith("#") && anchorRef.current) {
          return (
            <a
              href="#"
              onClick={(e) => {
                e.preventDefault();
                anchorRef.current?.(target.slice(1));
              }}
            >
              {children}
            </a>
          );
        }
        if (target && !/^https?:\/\//.test(target) && codeLink.test(target)) {
          return (
            <LinkIfExists codeLink={codeLink} target={target}>
              {(linked, title) =>
                linked ? (
                  <a href="#" className="code-link-a" {...linkProps(target)}>
                    {children}
                  </a>
                ) : (
                  <span title={title}>{children}</span>
                )
              }
            </LinkIfExists>
          );
        }
        const A = MD_COMPONENTS.a as any;
        return <A href={href}>{children}</A>;
      },
    };
  }, [codeLink, renderImage, sourceLines, foldHeadings]);
  return (
    <div className="md">
      <FoldReveal.Provider value={revealKey ?? 0}>
        <ReactMarkdown skipHtml remarkPlugins={foldHeadings ? MD_FOLD_PLUGINS : MD_PLUGINS} components={components}>
          {text}
        </ReactMarkdown>
      </FoldReveal.Provider>
    </div>
  );
}

/** ファイル全体のMarkdown。先頭の frontmatter を表にして、本文の前に出す（DEC-20261202-frontmatter-table） */
export function MarkdownFile({ text, sourceLines, ...rest }: Parameters<typeof Markdown>[0]) {
  const { meta, body } = useMemo(() => splitFrontMatter(text), [text]);
  // 本文の行は、frontmatter の行の分だけ後ろにずれる
  const skipped = sourceLines === undefined ? 0 : text.slice(0, text.length - body.length).split("\n").length - 1;
  return (
    <>
      {meta !== null && <FrontMatter meta={meta} />}
      <Markdown text={body} {...rest} sourceLines={sourceLines === undefined ? undefined : sourceLines + skipped} />
    </>
  );
}

/** キーと値に分けられない書き方なら、原文のまま出す */
function FrontMatter({ meta }: { meta: string }) {
  const rows = useMemo(() => frontMatterRows(meta), [meta]);
  if (meta.trim() === "") return null;
  if (!rows?.length)
    return (
      <pre className="frontmatter" aria-label="frontmatter">
        {meta}
      </pre>
    );
  return (
    <table className="frontmatter" aria-label="frontmatter">
      <tbody>
        {rows.map((r, i) => (
          <tr key={i}>
            <th scope="row">{r.key}</th>
            <td>{r.value || <span className="dim">—</span>}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** unified diff文字列の表示（HTMLとして実行しない）。lineNumbers：行に番号の属性を付ける（コメントを付けるため。DEC-20261223-diff-line-comments） */
export function UnifiedDiff({ text, truncated, binary, tooLarge, hunkTools, lineNumbers }: { text: string; truncated?: boolean; binary?: boolean; tooLarge?: boolean; hunkTools?: (index: number) => ReactNode; lineNumbers?: boolean }) {
  if (binary) return <div className="diff-note">{tr("バイナリ", "Binary")}</div>;
  if (tooLarge) return <div className="diff-note">{tr("大きすぎるため省略", "Omitted (too large)")}</div>;
  if (!text) return <div className="diff-note">{tr("差分なし", "No changes")}</div>;
  const lines = text.split("\n");
  let oldNo = 0;
  let newNo = 0;
  let hunk = -1;
  let header = true;
  // 位置を読めた塊だけ、行の番号を信じる（マージの差分 @@@ は読めない）
  let known = false;
  return (
    <div className="diff">
      {lines.map((l, i) => {
        let cls = "ctx";
        let o = "";
        let n = "";
        let tools: ReactNode = null;
        if (l.startsWith("diff ")) header = true;
        if (l.startsWith("@@")) {
          header = false;
          hunk += 1;
          tools = hunkTools?.(hunk) ?? null;
          const m = /@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(l);
          known = m !== null;
          if (m) {
            oldNo = Number(m[1]);
            newNo = Number(m[2]);
          }
          cls = "hunk";
        } else if (header) {
          // ファイル名・索引の行はすぐ上の見出しと重なるので出さない。名前や権限の変更など、ほかの情報は残す
          if (/^(diff |index |--- |\+\+\+ )/.test(l)) return null;
          cls = "meta";
        } else if (l.startsWith("\\")) {
          // 「\ No newline at end of file」はファイルの行ではない（数えると次の行の番号がずれる）
          cls = "meta";
        } else if (l.startsWith("+")) {
          cls = "add";
          n = String(newNo++);
        } else if (l.startsWith("-")) {
          cls = "del";
          o = String(oldNo++);
        } else if (l.length > 0 || i < lines.length - 1) {
          o = String(oldNo++);
          n = String(newNo++);
        }
        const line = lineNumbers && known && (n || o) ? { "data-l0": n || o, "data-l1": n || o, ...(n ? {} : { "data-side": "old" }) } : {};
        return (
          <div key={i} className={`dl dl-${cls}`} {...line}>
            <span className="ln">{o}</span>
            <span className="ln">{n}</span>
            <span className="dt">{l || " "}</span>
            {tools && <span className="dl-tools">{tools}</span>}
          </div>
        );
      })}
      {truncated && <div className="diff-note">{tr("以下省略", "Truncated")}</div>}
    </div>
  );
}

/** ドメイン側で計算した行差分（LineDiff）の表示。 */
export function LineDiffView({ diff }: { diff: any }) {
  if (!diff) return null;
  return (
    <div className="diff">
      <div className="diff-summary">
        +{fmtNum(diff.additions)} / −{fmtNum(diff.deletions)}
      </div>
      {diff.lines.map((l: any, i: number) => (
        <div key={i} className={`dl dl-${l.tag === "+" ? "add" : l.tag === "-" ? "del" : "ctx"}`}>
          <span className="ln">{l.oldNo ?? ""}</span>
          <span className="ln">{l.newNo ?? ""}</span>
          <span className="dt">
            {l.tag}
            {l.text || " "}
          </span>
        </div>
      ))}
      {diff.truncated && <div className="diff-note">{tr("以下省略", "Truncated")}</div>}
    </div>
  );
}

export interface BarSeries {
  key: string;
  label: string;
  className: string;
}

/** 積み上げ棒グラフ。端末のブロック文字（▁〜█・1/8刻み）と同じ見た目で描く。
 * フォントのグリフだと行の間に隙間が出るため、xterm.jsと同様にセルを下から fill/8 だけ塗る。値がない日は「未観測」（·）として0と区別する。 */
export function StackedBars({ days, series, height = 180, format }: { days: { day: string; values: Record<string, number | null>; observed: boolean }[]; series: BarSeries[]; height?: number; format: (v: number) => string }) {
  const rows = Math.max(4, Math.round(height / 18));
  const totals = days.map((d) => series.reduce((s, x) => s + (d.values[x.key] ?? 0), 0));
  const max = Math.max(1, ...totals);
  const n = days.length;
  // 棒の太さ（文字数）と間隔。日数が多いほど細くする
  const barW = n <= 7 ? 6 : n <= 14 ? 3 : n <= 31 ? 1 : 1;
  const gap = n <= 14 ? 2 : 1;
  // 日付ラベル（MM-DD・5文字）が重ならないよう、間引いて表示する
  const labelEvery = Math.max(1, Math.ceil(6 / (barW + gap)));
  const axis = Array.from({ length: rows }, (_, i) => {
    const r = rows - 1 - i;
    if (r === rows - 1) return format(max);
    if (r === 0) return "0";
    if (rows >= 6 && r === Math.floor((rows - 1) / 2)) return format(max / 2);
    return "";
  });
  const summary = days.map((d, i) => `${d.day} ${d.observed ? format(totals[i]) : tr("未観測", "Not observed")}`).join(tr("、", ", "));
  return (
    <div className="chart">
      <div className="tchart" role="img" aria-label={tr(`日別の積み上げ棒グラフ：${summary}`, `Stacked bar chart by day: ${summary}`)}>
        <div className="tchart-axis" aria-hidden="true">
          {axis.map((a, i) => (
            <div key={i} className="tchart-row">
              {a}
            </div>
          ))}
          <div className="tchart-label" />
        </div>
        {days.map((d, i) => {
          // 系列の境界を1/8セル単位に丸める（端末のブロック文字と同じ刻み）。1セルの中は系列ごとに塗り分ける
          let acc = 0;
          const bounds = series.map((s) => {
            acc += d.values[s.key] ?? 0;
            return { color: `var(--${s.className})`, end: Math.round((acc / max) * rows * 8) };
          });
          const cells = Array.from({ length: rows }, (_, k) => {
            const r = rows - 1 - k;
            if (!d.observed) return { ch: r === 0 ? "·".repeat(barW) : "", bg: undefined as string | undefined };
            const lo = r * 8;
            const stops: string[] = [];
            let start = 0;
            for (const b of bounds) {
              const from = Math.max(start, lo);
              const to = Math.min(b.end, lo + 8);
              if (to > from) stops.push(`${b.color} ${((from - lo) / 8) * 100}% ${((to - lo) / 8) * 100}%`);
              start = Math.max(start, b.end);
            }
            if (stops.length === 0) return { ch: "", bg: undefined };
            return { ch: "", bg: `linear-gradient(to top, ${stops.join(", ")}, transparent 0)` };
          });
          return (
            <div
              key={d.day}
              className="tchart-col"
              style={{ marginLeft: `${gap}ch`, minWidth: `${barW}ch` }}
              title={`${d.day}\n${d.observed ? series.map((s) => `${s.label}: ${d.values[s.key] === null || d.values[s.key] === undefined ? "—" : format(d.values[s.key] as number)}`).join("\n") : tr("未観測", "Not observed")}`}
            >
              {cells.map((c, k) => (
                <div key={k} className={`tchart-row ${d.observed ? "" : "tchart-none"}`} style={{ background: c.bg }}>
                  {c.ch}
                </div>
              ))}
              <div className="tchart-label">
                {i % labelEvery === 0 ? d.day.slice(5) : ""}
              </div>
            </div>
          );
        })}
      </div>
      <div className="legend">
        {series.map((s) => (
          <span key={s.key}>
            <span className={`legend-sw ${s.className}`} aria-hidden="true">
              █
            </span>
            {s.label}
          </span>
        ))}
        <span>
          <span className="legend-sw tchart-none" aria-hidden="true">
            ·
          </span>
          {tr("未観測", "Not observed")}
        </span>
      </div>
    </div>
  );
}

export function Toggle({ checked, onChange, label, disabled, hint }: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean; hint?: string }) {
  return (
    <label className={`toggle ${disabled ? "toggle-disabled" : ""}`}>
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      {hint ? <Hint text={hint}>{label}</Hint> : <span>{label}</span>}
    </label>
  );
}

export function KV({ items }: { items: [ReactNode, ReactNode][] }) {
  return (
    <dl className="kv">
      {items.map(([k, v], i) => (
        <div key={i} className="kv-row">
          <dt>{k}</dt>
          <dd>{v}</dd>
        </div>
      ))}
    </dl>
  );
}
