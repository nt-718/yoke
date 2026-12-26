// 課題（DEC-20261127-issues-in-app）の表示の判断（純粋関数。vitestで検証）。

/** 課題から「新しい作業」を開くときの値（DEC-20261129-ai-entry-and-library）：題名とURLを入れ、課題の写しも付ける。ブランチ等は自動 */
export function issueNewWork(item: { key: string; title: string; url: string }): { repos: string[]; title: string; objective: string; branch: string; base: string; issues: string[] } {
  return { repos: [], title: item.title, objective: `${item.title}\n${item.url || item.key}`, branch: "", base: "", issues: [item.key] };
}

/** 入力欄のBacklogのプロジェクトキー（カンマ・空白区切り、大文字にして重複を除く） */
export function parseBacklogKeys(text: string): string[] {
  const out: string[] = [];
  for (const k of text.split(/[\s,、]+/)) {
    const v = k.trim().toUpperCase();
    if (v && !out.includes(v)) out.push(v);
  }
  return out;
}
