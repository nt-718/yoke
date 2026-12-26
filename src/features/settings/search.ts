// 設定の検索（DEC-20261206-settings-search）。画面に出ている文言（見出し・項目名・ホバーの説明・選択肢）で絞り込む。
// 索引を別に持たないので、項目を足しても検索の対象から漏れない。

/** 比べやすい形にする（全角英数→半角、大文字→小文字、空白をまとめる） */
export function normalizeForSearch(s: string): string {
  return s.normalize("NFKC").toLowerCase().replace(/\s+/g, " ").trim();
}

/** 語をすべて含むか（空白区切りの AND）。空の検索語は何にでも当たる */
export function matchesQuery(text: string, query: string): boolean {
  const terms = normalizeForSearch(query).split(" ").filter(Boolean);
  if (terms.length === 0) return true;
  const hay = normalizeForSearch(text);
  return terms.every((t) => hay.includes(t));
}

/** 要素の検索対象の文：中の文字と、title・aria-label（ホバーの説明・アイコンのボタン） */
export function searchTextOf(el: Element): string {
  const parts = [el.textContent ?? ""];
  for (const n of [el, ...Array.from(el.querySelectorAll("[title],[aria-label]"))]) {
    const t = n.getAttribute("title");
    const a = n.getAttribute("aria-label");
    if (t) parts.push(t);
    if (a) parts.push(a);
  }
  return parts.join(" ");
}
