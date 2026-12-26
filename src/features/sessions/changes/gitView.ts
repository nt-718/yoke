// Git操作（DEC-20261127-git-in-app）の表示の判断（純粋関数。vitestで検証）。
import { plural, tr } from "../../../shared/i18n";

export interface RepoState {
  branch: string | null;
  upstream: string | null;
  ahead: number | null;
  behind: number | null;
  hasOrigin: boolean;
  operation: "merge" | "rebase" | "cherry-pick" | "revert" | null;
  staged: number;
  conflicted: number;
  stashes: { index: number; message: string }[];
  agents: string[];
  lastFetch: string | null;
}

/** upstreamとの差の表示。例「↑2 ↓1」「同期済み」「upstreamなし（未push 3）」 */
export function syncLabel(s: Pick<RepoState, "branch" | "upstream" | "ahead" | "behind">): string {
  if (!s.branch) return "detached";
  if (!s.upstream) return s.ahead ? tr(`upstreamなし・未push ${s.ahead}`, `No upstream · ${s.ahead} unpushed`) : tr("upstreamなし", "No upstream");
  const a = s.ahead ?? 0;
  const b = s.behind ?? 0;
  if (a === 0 && b === 0) return tr("同期済み", "In sync");
  return [a ? `↑${a}` : "", b ? `↓${b}` : ""].filter(Boolean).join(" ");
}

/** 既定のブランチ（直接pushする前に確認する） */
export function isProtectedBranch(name: string | null | undefined): boolean {
  return !!name && /^(main|master|develop|release(\/.*)?|production|staging)$/.test(name);
}

const OP_LABEL: Record<string, string> = { merge: "merge", rebase: "rebase", "cherry-pick": "cherry-pick", revert: "revert" };

/** 進行中の操作の案内 */
export function operationNotice(s: Pick<RepoState, "operation" | "conflicted">): string | null {
  if (!s.operation) return null;
  const op = OP_LABEL[s.operation] ?? s.operation;
  return s.conflicted > 0
    ? tr(`${op} の途中です。競合 ${s.conflicted} 件を解消してステージしてから「続ける」を押してください`, `${op} in progress. Resolve and stage ${plural(s.conflicted, "conflict")}, then press Continue`)
    : tr(`${op} の途中です。「続ける」で完了、「中止」で始める前に戻します`, `${op} in progress. Continue to finish, or Abort to go back to before it started`);
}

/** コミットできない理由（nullならできる） */
export function commitBlocker(message: string, staged: number, amend: boolean, conflicted: number): string | null {
  if (conflicted > 0) return tr("競合を解消してからコミットしてください", "Resolve conflicts before committing");
  if (!amend && staged === 0) return tr("ステージした変更がありません", "No staged changes");
  if (!amend && message.trim() === "") return tr("コミットメッセージを入力してください", "Enter a commit message");
  return null;
}

/** 操作の結果の短い表示（gitの出力の最後の意味のある行） */
export function outputSummary(output: string | null | undefined): string {
  const lines = String(output ?? "")
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l && !/^(hint:|remote:\s*$)/.test(l));
  return lines.length ? lines[lines.length - 1].slice(0, 200) : "";
}

/** ブランチ一覧の絞り込み（手元を先に。originにしかないものは origin/ を外して重複を除く） */
export function branchChoices(local: string[], remote: string[], filter: string): { name: string; remoteOnly: boolean }[] {
  const q = filter.trim().toLowerCase();
  const seen = new Set(local);
  const out = local.map((name) => ({ name, remoteOnly: false }));
  for (const r of remote) {
    const name = r.replace(/^origin\//, "");
    if (!seen.has(name)) {
      seen.add(name);
      out.push({ name, remoteOnly: true });
    }
  }
  return q ? out.filter((b) => b.name.toLowerCase().includes(q)) : out;
}
