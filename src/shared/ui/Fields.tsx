import { type ReactNode } from "react";
import { cycleIndex } from "../hints";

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
