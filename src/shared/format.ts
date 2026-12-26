// 表示用の整形とラベル。未取得（null/undefined）は「—」で示し、0と区別する。
import { labels, locale, tr } from "./i18n";

export const PROCESS_STATE: Record<string, { label: string; tone: string }> = labels(() => ({
  starting: { label: tr("起動中", "Starting"), tone: "info" },
  running: { label: tr("稼働中", "Running"), tone: "teal" },
  stopping: { label: tr("停止中", "Stopping"), tone: "info" },
  exited: { label: tr("終了", "Exited"), tone: "muted" },
  failed: { label: tr("起動失敗", "Failed to start"), tone: "red" },
  lost: { label: tr("切断", "Lost"), tone: "red" },
}));

export const ACTIVITY: Record<string, { label: string; tone: string }> = labels(() => ({
  unknown: { label: tr("詳細状態不明", "Status unknown"), tone: "muted" },
  working: { label: tr("作業中", "Working"), tone: "teal" },
  awaiting_approval: { label: tr("承認待ち", "Needs approval"), tone: "amber" },
  awaiting_input: { label: tr("入力待ち", "Needs input"), tone: "amber" },
  response_finished: { label: tr("応答終了", "Response finished"), tone: "info" },
}));

export const ADAPTER: Record<string, string> = labels(() => ({ claude_code: "Claude Code", codex: "Codex", shell: tr("シェル", "Shell") }));

export const KNOWLEDGE_KIND: Record<string, string> = labels(() => ({ memory: tr("メモリ", "Memory"), rule: tr("ルール", "Rule"), native_auto_memory: tr("ネイティブ自動メモリ", "Native auto memory") }));
export const SCOPE: Record<string, string> = labels(() => ({ personal: tr("個人", "Personal"), project: tr("プロジェクト", "Project"), task: tr("タスク", "Task") }));
export const VERIFICATION: Record<string, string> = labels(() => ({ draft: tr("下書き", "Draft"), confirmed: tr("確認済み", "Confirmed"), needs_review: tr("要確認", "Needs review") }));
export const DEPLOY_STATE: Record<string, string> = labels(() => ({
  draft: tr("下書き", "Draft"),
  prepared: tr("準備済み", "Prepared"),
  deployed: tr("配置済み", "Deployed"),
  read_confirmed: tr("読込確認済み", "Load confirmed"),
  outdated: tr("古い版", "Outdated"),
  conflict: tr("競合", "Conflict"),
  unsupported: tr("未対応", "Unsupported"),
  missing: tr("配置先なし", "Target missing"),
}));
export const QUALITY: Record<string, string> = labels(() => ({ reported: tr("CLI報告", "Reported by CLI"), derived: tr("導出", "Derived"), estimated: tr("推定", "Estimated"), unknown: tr("不明", "Unknown") }));

/** エージェント（セッション）の表示名：付けた名前、なければタスク名。 */
export function sessionName(r: { sessionTitle?: string | null; taskTitle?: string | null } | null | undefined): string {
  const n = r?.sessionTitle?.trim();
  return n || r?.taskTitle || "";
}

/** 表示名にエージェントのアイコンを添える（「🔍 レビュー専用」）。アイコンがなければ表示名だけ。 */
export function sessionLabel(r: { agentIcon?: string | null; sessionTitle?: string | null; taskTitle?: string | null } | null | undefined): string {
  const icon = r?.agentIcon?.trim();
  const name = sessionName(r);
  return icon ? `${icon} ${name}` : name;
}

/** 実効の活動表示。プロセスが動いていないなら古い活動を出さない。 */
export function effectiveActivity(processState: string, activity: string): { label: string; tone: string } {
  if (!["running", "stopping", "starting"].includes(processState)) return PROCESS_STATE[processState] ?? { label: processState, tone: "muted" };
  // 細かい状態は分からなくても、プロセスは生きている。終了（灰色の塗り）と見分けるため、作業中の色の中抜き（DEC-20261210-dashboard-visual-hierarchy）
  if (activity === "unknown") return { label: tr("稼働中・詳細状態不明", "Running, status unknown"), tone: "live-unknown" };
  return ACTIVITY[activity] ?? { label: activity, tone: "muted" };
}

export function fmtNum(v: number | null | undefined, digits = 0): string {
  if (v === null || v === undefined || Number.isNaN(v)) return "—";
  return v.toLocaleString(locale(), { maximumFractionDigits: digits, minimumFractionDigits: digits });
}

export function fmtTokens(v: number | null | undefined): string {
  if (v === null || v === undefined) return "—";
  if (Math.abs(v) >= 1_000_000) return `${(v / 1_000_000).toFixed(2)}M`;
  if (Math.abs(v) >= 1_000) return `${(v / 1000).toFixed(1)}k`;
  return fmtNum(v);
}

export function fmtUsd(v: number | null | undefined): string {
  if (v === null || v === undefined) return "—";
  return `$${v.toFixed(v < 1 ? 3 : 2)}`;
}

export function fmtPct(v: number | null | undefined): string {
  if (v === null || v === undefined) return "—";
  return `${v.toFixed(v < 10 ? 1 : 0)}%`;
}

export function fmtTime(iso: string | null | undefined, tz?: string): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleString(locale(), { timeZone: tz, month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

export function fmtRelative(iso: string | null | undefined): string {
  if (!iso) return "—";
  const t = new Date(iso).getTime();
  if (Number.isNaN(t)) return "—";
  const s = Math.round((Date.now() - t) / 1000);
  if (s < 5) return tr("たった今", "just now");
  if (s < 60) return tr(`${s}秒前`, `${s}s ago`);
  if (s < 3600) return tr(`${Math.floor(s / 60)}分前`, `${Math.floor(s / 60)}m ago`);
  if (s < 86400) return tr(`${Math.floor(s / 3600)}時間前`, `${Math.floor(s / 3600)}h ago`);
  return tr(`${Math.floor(s / 86400)}日前`, `${Math.floor(s / 86400)}d ago`);
}

export function fmtDuration(fromIso: string | null | undefined, toIso?: string | null): string {
  if (!fromIso) return "—";
  const a = new Date(fromIso).getTime();
  const b = toIso ? new Date(toIso).getTime() : Date.now();
  if (Number.isNaN(a) || Number.isNaN(b)) return "—";
  const s = Math.max(0, Math.round((b - a) / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h > 0) return tr(`${h}時間${m}分`, `${h}h ${m}m`);
  if (m > 0) return tr(`${m}分`, `${m}m`);
  return tr(`${s}秒`, `${s}s`);
}

export function localDate(d = new Date()): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

/**
 * 指定したタイムゾーンでの日付（YYYY-MM-DD）。集計の「今日」と境目を、設定のタイムゾーンにそろえるために使う（DEC-20261212-today-by-timezone）。
 * タイムゾーンが未指定・不正なら Mac の日付を返す。
 */
export function dateInZone(timeZone: string | null | undefined, d = new Date()): string {
  if (!timeZone) return localDate(d);
  try {
    const parts = new Intl.DateTimeFormat("en-US", { timeZone, year: "numeric", month: "2-digit", day: "2-digit" }).formatToParts(d);
    const get = (t: string) => parts.find((p) => p.type === t)?.value ?? "";
    return `${get("year")}-${get("month")}-${get("day")}`;
  } catch {
    return localDate(d);
  }
}

export function addDays(date: string, n: number): string {
  const [y, m, d] = date.split("-").map(Number);
  const dt = new Date(y, m - 1, d + n);
  return localDate(dt);
}

/** トークンの総数。出せない場合はnull（部分計測）。 */
export function tokenTotal(tokens: any): number | null {
  return tokens?.derived?.total ?? null;
}

export function shortHash(h: string | null | undefined): string {
  return h ? h.slice(0, 8) : "—";
}

/** プロジェクトの識別色（タブ・ペインの帯）。対応待ち（アンバー）・失敗（赤）と紛れない色だけを使い、必ず名前と併記する。 */
// 色はCSS変数（--proj-0〜7）で、配色（ダーク／ライト）ごとに styles.css で決める
const PROJECT_COLOR_COUNT = 8;
export function projectColor(projectId: string | null | undefined): string {
  if (!projectId) return "var(--border)";
  let h = 0;
  for (let i = 0; i < projectId.length; i++) h = (h * 31 + projectId.charCodeAt(i)) >>> 0;
  return `var(--proj-${h % PROJECT_COLOR_COUNT})`;
}

/** Markdownの依頼文を1行の要約にする（見出し・表・強調・リンク・コードの記号を外す。表示用） */
export function plainOneLine(md: string | null | undefined): string {
  if (!md) return "";
  return md
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l !== "" && !/^\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?$/.test(l) && !/^(```|~~~)/.test(l))
    .map((l) =>
      l
        .replace(/^#{1,6}\s+/, "")
        .replace(/^>\s?/, "")
        .replace(/^([-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?/, "")
        .replace(/^\|\s*|\s*\|$/g, "")
        .replace(/\s*\|\s*/g, tr("・", " · "))
        .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/(\*\*|__|~~)(.+?)\1/g, "$2")
        .replace(/`([^`]*)`/g, "$1"),
    )
    .filter((l) => l !== "")
    .join(tr(" ／ ", " / "));
}

const SIGNALS: Record<number, string> = { 1: "SIGHUP", 2: "SIGINT", 3: "SIGQUIT", 6: "SIGABRT", 9: "SIGKILL", 11: "SIGSEGV", 13: "SIGPIPE", 15: "SIGTERM" };

/** 終了シグナルの表示（"Terminated: 15" → "シグナル15・SIGTERM"。括弧の中に置くので括弧を使わない） */
export function signalLabel(s: string | null | undefined): string {
  if (!s) return "";
  const m = /(\d+)\s*$/.exec(s);
  if (!m) return tr(`シグナル ${s}`, `signal ${s}`);
  const n = Number(m[1]);
  return SIGNALS[n] ? tr(`シグナル${n}・${SIGNALS[n]}`, `signal ${n} · ${SIGNALS[n]}`) : tr(`シグナル${n}`, `signal ${n}`);
}

const CHANNEL: Record<string, string> = labels(() => ({ hook: "hooks", statusline: "status line", otel: "OpenTelemetry", app_server: "app-server", host: "yoke", demo: tr("デモ", "Demo") }));

/** 取得元の表示（"claude_code:statusline" → "Claude Codeのstatus line"、"hook" → "hooks"） */
export function sourceLabel(s: string | null | undefined): string {
  if (!s) return "";
  const [a, c] = s.includes(":") ? s.split(":", 2) : [null, s];
  const ch = CHANNEL[c] ?? c;
  if (!a) return ch;
  const ad = a === "system" ? "yoke" : (ADAPTER[a] ?? a);
  return tr(`${ad}の${ch}`, `${ad} ${ch}`);
}
