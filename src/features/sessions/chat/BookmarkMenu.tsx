import { useEffect, useRef, useState } from "react";
import { Icon } from "../../../shared/ui";
import { tr } from "../../../shared/i18n";
import { fmtTime } from "../../../shared/format";
import { bookmarkLabel, toggleBookmark, type Bookmark } from "./bookmarks";

/** 発言の印の切り替え（DEC-20261218-chat-bookmarks）。付いている発言は印を常に出す（.msg-act.on） */
export function BookmarkToggle({ runId, itemId, mark }: { runId: string; itemId: string; mark: Bookmark | undefined }) {
  const [busy, setBusy] = useState(false);
  const label = mark ? tr("ブックマークを外す", "Remove bookmark") : tr("ブックマーク", "Bookmark");
  return (
    <button
      className={`iconbtn msg-act msg-bookmark${mark ? " on" : ""}`}
      title={label}
      aria-label={label}
      aria-pressed={!!mark}
      disabled={busy}
      onClick={() => {
        setBusy(true);
        void toggleBookmark(runId, itemId, mark).finally(() => setBusy(false));
      }}
    >
      <Icon name="bookmark" size={14} />
    </button>
  );
}

/** チャットの右上：この会話のブックマークの一覧。押すとその発言へ飛ぶ（DEC-20261218-chat-bookmarks） */
export function BookmarkMenu({ list, onGo }: { list: Bookmark[]; onGo: (itemId: string) => void }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);
  return (
    <div className="chat-bookmarks" ref={ref}>
      <button className="iconbtn chat-bookmarks-btn" aria-expanded={open} title={tr(`この会話のブックマーク（${list.length}件）`, `Bookmarks in this conversation (${list.length})`)} onClick={() => setOpen(!open)}>
        <Icon name="bookmark" size={13} />
        {list.length}
      </button>
      {open && (
        <ul className="chat-bookmarks-list" role="menu">
          {list.map((b) => (
            <li key={b.id}>
              <button
                role="menuitem"
                className="chat-bookmarks-item"
                onClick={() => {
                  setOpen(false);
                  onGo(b.itemId);
                }}
              >
                <span className="dim">{b.role === "user" ? tr("自分", "You") : "AI"}</span>
                <span className="ellipsis">{bookmarkLabel(b)}</span>
                {b.itemTs && <span className="dim">{fmtTime(b.itemTs)}</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
