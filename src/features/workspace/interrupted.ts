// 途切れたセッションの帯の文言（DEC-20261201-resume-interrupted-sessions）。純粋関数。
import { plural, tr } from "../../shared/i18n";

export interface Interrupted {
  runId: string;
  label: string;
  projectName: string;
  resumable: boolean;
  reason: string | null;
}

export interface ResumeResult {
  resumed: { oldRunId: string; runId: string; label: string }[];
  skipped: { runId: string; label: string; reason: string }[];
}

/** 再開できるものがなければ null（押しても何も起きない帯は出さない） */
export function barText(list: Interrupted[]): { count: number; names: string; detail: string } | null {
  const ok = list.filter((x) => x.resumable);
  if (ok.length === 0) return null;
  return {
    count: ok.length,
    names: ok.map((x) => x.label).join(tr("・", " · ")),
    detail: list.map((x) => `${x.label} — ${x.projectName}${x.resumable ? "" : tr(`（${x.reason ?? "再開できません"}）`, ` (${x.reason ?? "can't be resumed"})`)}`).join("\n"),
  };
}

/** 再開できなかったものは、理由とともに知らせる */
export function resumeToast(r: ResumeResult): { kind: "success" | "info" | "error"; text: string } {
  const bad = r.skipped;
  const done = r.resumed.length;
  if (bad.length === 0) return { kind: "success", text: tr(`${done}件を再開しました`, `Resumed ${plural(done, "session")}`) };
  const first = tr(`${bad[0].label}：${bad[0].reason}`, `${bad[0].label}: ${bad[0].reason}`);
  const rest = bad.length > 1 ? tr(`（ほか${bad.length - 1}件）`, ` (and ${bad.length - 1} more)`) : "";
  const head = done ? tr(`${done}件を再開しました。`, `Resumed ${plural(done, "session")}. `) : "";
  return { kind: done ? "info" : "error", text: tr(`${head}再開していません：${first}${rest}`, `${head}Not resumed: ${first}${rest}`) };
}
