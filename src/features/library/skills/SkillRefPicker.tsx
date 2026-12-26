// スキルの本文のカーソル位置に、知識への参照を入れる（DEC-20261226-task-orchestration）。
import type { RefObject } from "react";
import { call } from "../../../shared/api/ipc";
import { useQuery } from "../../../shared/api/useQuery";
import { tr } from "../../../shared/i18n";
import { insertAt, refText } from "./skillRef";

export function SkillRefPicker({ area, value, onChange, disabled }: { area: RefObject<HTMLTextAreaElement | null>; value: string; onChange: (v: string) => void; disabled?: boolean }) {
  const q = useQuery(["knowledge"], () => call<any[]>("knowledge_list", { filter: {} }), []);
  const items = (q.data ?? []).filter((k) => !k.archivedAt);
  if (items.length === 0) return null;
  const pick = (id: string) => {
    const k = items.find((x) => x.id === id);
    const el = area.current;
    if (!k || !el) return;
    const r = insertAt(value, el.selectionStart, el.selectionEnd, refText(k));
    onChange(r.text);
    // 入れた文の後ろから続けて書ける
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(r.caret, r.caret);
    });
  };
  return (
    <select
      className="select-quiet"
      value=""
      disabled={disabled}
      aria-label={tr("参照を挿入", "Insert reference")}
      title={tr("カーソルの位置に、知識を読む手順を入れます。本文は写しません。任せた作業では、その手順になったときだけ読みます", "Inserts a step that reads a knowledge item at the cursor. The body isn't copied. In handed-off work it's read only when that step is reached")}
      onChange={(e) => pick(e.target.value)}
    >
      <option value="">{tr("＋ 参照を挿入", "+ Insert reference")}</option>
      {items.map((k) => (
        <option key={k.id} value={k.id}>
          {k.title}
        </option>
      ))}
    </select>
  );
}
