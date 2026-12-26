import { tr } from "../../shared/i18n";

/** 一覧の絞り込み。閉じたままでも条件が読めるよう「名前：値」で出す（DEC-20261226-library-two-columns） */
export function LibrarySelect({ label, value, onChange, options, title }: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** 値と表示。先頭は「すべて」（値は空） */
  options: [string, string][];
  title?: string;
}) {
  return (
    <select aria-label={label} title={title} value={value} onChange={(e) => onChange(e.target.value)}>
      {options.map(([v, text]) => (
        <option key={v} value={v}>
          {tr(`${label}：${text}`, `${label}: ${text}`)}
        </option>
      ))}
    </select>
  );
}
