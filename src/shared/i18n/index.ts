// 表示言語（日本語・英語。DEC-20261130-english-support）。文言は使う場所に日英を並べて書く：tr("設定", "Settings")。
// 言語を切り替えると画面全体を描き直す（main.tsx）。モジュールの最上位（定数の初期化）で tr を呼ぶと
// 切替後も前の言語のまま残るため、関数・コンポーネントの中で呼ぶ（tools/checks/check-i18n.mjs が検出する）。
import { useSyncExternalStore } from "react";

export type Lang = "ja" | "en";
export type LangPref = "system" | Lang;
export const LANG_PREFS: LangPref[] = ["system", "ja", "en"];

const KEY = "yoke.ui.lang";

export function parseLangPref(v: unknown): LangPref {
  return v === "ja" || v === "en" ? v : "system";
}

/** 起動直後の言語：前回の言語 → ブラウザの言語。実際の言語は本体（app_info）が決め、違えば描き直す。 */
export function initialLang(cached: string | null, system: string | undefined): Lang {
  if (cached === "ja" || cached === "en") return cached;
  return system === undefined || /^ja\b/i.test(system) ? "ja" : "en";
}

function read(): Lang {
  // 画面のない環境（テスト）は日本語に固定する
  if (typeof window === "undefined") return "ja";
  let cached: string | null = null;
  try {
    cached = localStorage.getItem(KEY);
  } catch {
    /* 読めなければブラウザの言語で始める */
  }
  return initialLang(cached, navigator.language);
}

let current: Lang = read();
const listeners = new Set<() => void>();

export function lang(): Lang {
  return current;
}

export function setLang(l: Lang) {
  if (typeof document !== "undefined") document.documentElement.lang = l;
  try {
    if (typeof window !== "undefined") localStorage.setItem(KEY, l);
  } catch {
    /* 保存できなくても表示は変える */
  }
  if (l === current) return;
  current = l;
  for (const f of listeners) f();
}

export function useLang(): Lang {
  return useSyncExternalStore(
    (f) => {
      listeners.add(f);
      return () => listeners.delete(f);
    },
    () => current,
  );
}

/** 表示言語の文言を選ぶ。値の埋め込みはテンプレート文字列で書く：tr(`${n}件`, plural(n, "item")) */
export function tr<T>(ja: T, en: T): T {
  return current === "en" ? en : ja;
}

/**
 * 言語ごとに作るラベルの表（定数の代わり）。読むたびに今の言語の表を見る：
 * const LABEL = labels(() => ({ a: tr("あ", "A") }))。配列には使えない（関数にする）。
 */
export function labels<T extends object>(make: () => T): T {
  const cache: Partial<Record<Lang, T>> = {};
  const cur = () => (cache[current] ??= make()) as any;
  return new Proxy({} as T, {
    get: (_, k) => cur()[k],
    has: (_, k) => k in cur(),
    ownKeys: () => Reflect.ownKeys(cur()),
    getOwnPropertyDescriptor: (_, k) => Object.getOwnPropertyDescriptor(cur(), k),
  });
}

/** 英語の複数形：plural(1, "item") → "1 item"、plural(3, "branch", "branches") → "3 branches" */
export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;
}

/** 日時・数値の整形に使うロケール */
export function locale(): "ja-JP" | "en-US" {
  return tr("ja-JP", "en-US");
}

/** 言語の設定の選択肢。言語名はその言語で書く（読めない言語の画面からでも戻せる） */
export function langPrefLabel(p: LangPref): string {
  // i18n-ignore
  if (p === "ja") return "日本語";
  if (p === "en") return "English";
  return tr("システムに合わせる", "Match system");
}
