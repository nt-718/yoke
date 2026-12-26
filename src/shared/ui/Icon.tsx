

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
