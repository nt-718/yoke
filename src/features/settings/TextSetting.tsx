import { useEffect, useState, type ReactNode } from "react";
import { Field } from "../../shared/ui";

/** 文字の設定。欄を離れる・Enter で保存する（DEC-20261130-wording-and-visuals：設定は変えたらすぐ保存し、保存ボタンを置かない） */
export function TextSetting({ label, hint, note, value, onSave, type = "text", multiline, mono, ...rest }: { label: string; hint?: string; note?: ReactNode; value: string; onSave: (v: string) => unknown; type?: "text" | "number"; multiline?: boolean; mono?: boolean; placeholder?: string; list?: string; min?: number; max?: number }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const commit = async () => {
    if (text === value) return;
    if ((await onSave(text)) === false) setText(value);
  };
  return (
    <Field label={label} hint={hint} note={note}>
      {multiline ? (
        <textarea rows={3} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} spellCheck={false} />
      ) : (
        <input
          {...rest}
          type={type}
          className={mono ? "mono" : undefined}
          value={text}
          spellCheck={false}
          onChange={(e) => setText(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) e.currentTarget.blur();
          }}
        />
      )}
    </Field>
  );
}
