// 検索バー（DEC-20261201-chat-terminal-search）。チャットと端末で同じ見た目・同じキー：Enter 次、⇧Enter 前、Esc 閉じる。
import { useEffect, useRef } from "react";
import { Icon } from "../../shared/ui";
import { isImeComposing } from "../../shared/ime";
import { tr } from "../../shared/i18n";
import { countLabel } from "./match";
import { useFind } from "./store";

export interface FindResult {
  index: number;
  count: number;
  limited: boolean;
}

export function FindBar({ result, invalid, onStep, onClose }: { result: FindResult; /** 正規表現の書き間違い */ invalid: boolean; onStep: (dir: 1 | -1) => void; onClose: () => void }) {
  const { query, caseSensitive, regex, nonce, set } = useFind();
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, [nonce]);
  const none = query !== "" && !invalid && result.count === 0;
  const count = query === "" ? "" : invalid ? tr("式の誤り", "Invalid") : countLabel(result.index, result.count, result.limited);
  return (
    <div
      className="findbar"
      role="search"
      onKeyDown={(e) => {
        if (isImeComposing(e)) return;
        // 画面のキー（Esc で入力欄から抜ける等）へ渡さない。⌘のキーはアプリのショートカットとして通す
        if (!e.metaKey) e.stopPropagation();
        if (e.key === "Escape") {
          e.preventDefault();
          onClose();
        } else if (e.key === "Enter" && e.target === input.current) {
          e.preventDefault();
          onStep(e.shiftKey ? -1 : 1);
        }
      }}
    >
      <input ref={input} className={`findbar-input ${none || invalid ? "findbar-none" : ""}`} value={query} placeholder={tr("検索", "Find")} aria-label={tr("検索", "Find")} aria-invalid={invalid || undefined} spellCheck={false} autoCorrect="off" autoCapitalize="off" onChange={(e) => set({ query: e.target.value })} />
      <span className="findbar-count" aria-live="polite">
        {count}
      </span>
      <button className={`iconbtn findbar-opt ${caseSensitive ? "on" : ""}`} aria-pressed={caseSensitive} title={tr("大文字と小文字を区別", "Match case")} aria-label={tr("大文字と小文字を区別", "Match case")} onClick={() => set({ caseSensitive: !caseSensitive })}>
        Aa
      </button>
      <button className={`iconbtn findbar-opt ${regex ? "on" : ""}`} aria-pressed={regex} title={tr("正規表現", "Regular expression")} aria-label={tr("正規表現", "Regular expression")} onClick={() => set({ regex: !regex })}>
        .*
      </button>
      <button className="iconbtn" title={tr("前 (⇧↩)", "Previous (⇧↩)")} aria-label={tr("前", "Previous")} disabled={result.count === 0} onClick={() => onStep(-1)}>
        ↑
      </button>
      <button className="iconbtn" title={tr("次 (↩)", "Next (↩)")} aria-label={tr("次", "Next")} disabled={result.count === 0} onClick={() => onStep(1)}>
        ↓
      </button>
      <button className="iconbtn" title={tr("閉じる (Esc)", "Close (Esc)")} aria-label={tr("閉じる", "Close")} onClick={onClose}>
        <Icon name="close" size={12} />
      </button>
    </div>
  );
}
