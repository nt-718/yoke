// 活動履歴（DEC-20261126-activity-history-per-request）の表示用の整形。データはRustの run_activity が依頼ごとにまとめて返す。
import { locale, plural, tr } from "../../../shared/i18n";

export interface ToolStep {
  type: "tool";
  ts: string | null;
  name: string;
  title: string;
  status: "ok" | "error" | "rejected" | "waiting" | "running" | "unknown";
  durationSec: number | null;
  additions: number;
  deletions: number;
  approval: { waitedSec: number | null; state: string } | null;
}
export interface NoteStep {
  type: "note";
  ts: string;
  text: string;
  tone: "info" | "warn" | "error";
}
export type Step = ToolStep | NoteStep;

export interface Turn {
  index: number;
  startedAt: string;
  prompt: string;
  endedAt: string | null;
  outcome: "finished" | "failed" | "interrupted" | "working" | "unknown";
  durationSec: number | null;
  toolCount: number;
  failedCount: number;
  editedFiles: number;
  additions: number;
  deletions: number;
  reply: string | null;
  steps: Step[];
  stepsOmitted: number;
}

/** 秒数を「<1秒」「8秒」「1分12秒」「1時間5分」にする */
export function fmtSeconds(sec: number | null | undefined): string {
  if (sec == null || sec < 0) return "";
  if (sec < 1) return tr("1秒未満", "<1s");
  if (sec < 60) return tr(`${Math.round(sec)}秒`, `${Math.round(sec)}s`);
  if (sec < 3600) {
    const m = Math.floor(sec / 60);
    const s = Math.round(sec % 60);
    return s ? tr(`${m}分${s}秒`, `${m}m ${s}s`) : tr(`${m}分`, `${m}m`);
  }
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  return m ? tr(`${h}時間${m}分`, `${h}h ${m}m`) : tr(`${h}時間`, `${h}h`);
}

/** 依頼の終わり方。終わり方が分からない（Stopが届かないCLI等）ときは何も出さない */
export function outcomeLabel(o: Turn["outcome"]): { label: string; tone: string } | null {
  switch (o) {
    case "finished":
      return { label: tr("応答終了", "Response finished"), tone: "done" };
    case "failed":
      return { label: tr("エラーで終了", "Ended with an error"), tone: "red" };
    case "interrupted":
      return { label: tr("中断", "Interrupted"), tone: "amber" };
    case "working":
      return { label: tr("作業中", "Working"), tone: "teal" };
    default:
      return null;
  }
}

/** ツールの結果。成功は表示しない（失敗・拒否・待ち・実行中・結果なしだけを出す） */
export function toolStatusLabel(s: ToolStep["status"]): { label: string; tone: string } | null {
  switch (s) {
    case "error":
      return { label: tr("失敗", "Failed"), tone: "red" };
    case "rejected":
      return { label: tr("拒否", "Denied"), tone: "amber" };
    case "waiting":
      return { label: tr("承認待ち", "Needs approval"), tone: "amber" };
    case "running":
      return { label: tr("実行中", "Running"), tone: "teal" };
    case "unknown":
      return { label: tr("結果なし", "No result"), tone: "muted" };
    default:
      return null;
  }
}

/** ツール行の補足：承認を待った時間、変更行数、所要時間（1秒以上のときだけ） */
export function toolMeta(t: ToolStep): string[] {
  const out: string[] = [];
  if (t.approval) {
    if (t.approval.waitedSec != null) out.push(tr(`承認まで${fmtSeconds(t.approval.waitedSec)}`, `approved after ${fmtSeconds(t.approval.waitedSec)}`));
    else if (t.approval.state !== "open") out.push(tr("承認は未解決", "approval unresolved"));
  }
  if (t.additions || t.deletions) out.push(`+${t.additions} −${t.deletions}`);
  if (t.durationSec != null && t.durationSec >= 1) out.push(fmtSeconds(t.durationSec));
  return out;
}

/** 依頼の見出しの下に出す1行：「ツール5回（失敗1）・2ファイル編集 +12 −3・1分12秒」 */
export function turnSummary(t: Turn): string {
  const parts: string[] = [];
  if (t.toolCount > 0) parts.push(tr(`ツール${t.toolCount}回${t.failedCount ? `（失敗・拒否${t.failedCount}）` : ""}`, `${plural(t.toolCount, "tool call")}${t.failedCount ? ` (${t.failedCount} failed or denied)` : ""}`));
  else parts.push(tr("ツールなし", "No tools"));
  if (t.editedFiles > 0) parts.push(tr(`${t.editedFiles}ファイル編集 +${t.additions} −${t.deletions}`, `${plural(t.editedFiles, "file")} edited +${t.additions} −${t.deletions}`));
  const d = fmtSeconds(t.durationSec);
  if (d) parts.push(d);
  return parts.join(tr("・", " · "));
}

/** 時刻 HH:MM（同じ分の中の順番はリストの並びで分かる） */
export function hm(ts: string | null | undefined): string {
  if (!ts) return "";
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

/** ファイルを対象にするツール（表示はファイル名側を残す） */
const FILE_TOOLS = new Set(["Read", "Write", "Edit", "MultiEdit", "NotebookRead", "NotebookEdit"]);

/** ツール行の対象。ファイルのパスは末尾（ファイル名と親フォルダ）を残し、先頭を省く（全体はツールチップ） */
export function stepTarget(name: string, title: string): string {
  if (!FILE_TOOLS.has(name) || /\s/.test(title)) return title;
  const parts = title.split("/").filter(Boolean);
  if (parts.length <= 2) return title;
  // 親フォルダまで入れると長いときはファイル名だけ（右パネルの幅で切れないように）
  const tail = parts.slice(-2).join("/");
  return tail.length > 28 ? `…/${parts[parts.length - 1]}` : `…/${tail}`;
}
