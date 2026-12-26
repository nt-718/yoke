// 自動化（DEC-20261127-automations）の画面用の型・変換・要約。判定と実行はRust側（domain::automation / app::automations）。
import { labels, plural, tr } from "../../shared/i18n";
import { EMPTY_LAUNCH, launchFields, launchPatch, type LaunchFields } from "../projects/taskLaunch";

// タスクのステータス（とそれを使うトリガー・アクション）は廃止した（DEC-20261127-archive-instead-of-status）
export type EventKind = "response_finished" | "approval_waiting" | "process_exited";
export type ActionKind = "create_task" | "launch_task" | "send_prompt" | "notify";
export type ScheduleType = "daily" | "interval" | "once";
export type TriggerKind = "schedule" | "event";
/** スケジュールで見に行くもの（DEC-20261208-scheduled-tasks-and-pr-checks）。空なら決まった時刻に1回動く。
 * 保存の形は別のきっかけ（{kind: "github"}）だが、画面ではスケジュールの一部として扱う */
export type Watch = "" | "github_review";

export interface AutomationForm {
  name: string;
  enabled: boolean;
  triggerKind: TriggerKind;
  scheduleType: ScheduleType;
  time: string;
  weekdays: number[];
  minutes: number;
  at: string;
  event: EventKind;
  fProjectId: string;
  fTaskId: string;
  fExit: "" | "success" | "failure";
  fWaiting: number;
  /** 見に行くもの（間隔の繰り返しだけ）と、GitHub で確認するリポジトリ */
  watch: Watch;
  ghScope: "project" | "all";
  actionKind: ActionKind;
  aTaskId: string;
  /** タスクを作るプロジェクトと、そのタスクの起動の設定（DEC-20261205-task-agent-model-mode） */
  aProjectId: string;
  launch: LaunchFields;
  prompt: string;
  ifRunning: "skip" | "send" | "launch";
  message: string;
  maxPerRun: number;
  maxPerHour: number;
  catchUp: boolean;
}

export const weekdayLabels = () => [tr("月", "Mon"), tr("火", "Tue"), tr("水", "Wed"), tr("木", "Thu"), tr("金", "Fri"), tr("土", "Sat"), tr("日", "Sun")];

export const EVENT_LABEL: Record<EventKind, string> = labels(() => ({
  response_finished: tr("応答終了", "Response finished"),
  approval_waiting: tr("承認待ちが続いた", "Waiting for approval"),
  process_exited: tr("CLIが終了", "CLI exited"),
}));

export const ACTION_LABEL: Record<ActionKind, string> = labels(() => ({
  create_task: tr("タスクを作って起動", "Create a task and launch"),
  launch_task: tr("起動", "Launch"),
  send_prompt: tr("送信", "Send"),
  notify: tr("通知", "Notify"),
}));

export const OUTCOME: Record<string, { label: string; tone: string }> = labels(() => ({
  running: { label: tr("実行中", "Running"), tone: "info" },
  done: { label: tr("実行", "Ran"), tone: "teal" },
  skipped: { label: tr("見送り", "Skipped"), tone: "muted" },
  failed: { label: tr("失敗", "Failed"), tone: "red" },
  missed: { label: tr("未起動で見送り", "Missed (not running)"), tone: "amber" },
}));

/** トリガーで選べるアクション。
 * 承認待ち・CLI終了のときは依頼を送れない（承認画面への入力になるため）。
 * タスクを作るのはスケジュールだけ（作ったタスクのイベントでまたタスクを作り続けないように）。
 * 見に行くものがあると見つけた1件ごとに動くので、決まったタスクの起動・送信は選べない。 */
export function actionsFor(triggerKind: TriggerKind, event: EventKind, watch: Watch = ""): ActionKind[] {
  if (triggerKind === "schedule" && watch) return ["create_task", "notify"];
  if (triggerKind === "schedule") return ["create_task", "launch_task", "send_prompt", "notify"];
  if (event === "approval_waiting" || event === "process_exited") return ["launch_task", "notify"];
  return ["launch_task", "send_prompt", "notify"];
}

/** 既存のタスクを必ず指定する必要があるか（スケジュールにはイベントのタスクがない） */
export function needsTask(f: Pick<AutomationForm, "triggerKind" | "actionKind"> & { watch?: Watch }): boolean {
  return f.triggerKind === "schedule" && !f.watch && (f.actionKind === "launch_task" || f.actionKind === "send_prompt");
}

/** GitHub のレビュー依頼で、頼むことの初期値 */
export function reviewPromptDefault(): string {
  return tr(
    "このPRをレビューしてください。作業フォルダのブランチは切り替えないでください（ほかのレビューも同じフォルダで動いています）。\n" +
      "- 説明と差分：`gh pr view <番号>`、`gh pr diff <番号>`\n" +
      "- 差分の周りのコード：`git fetch origin pull/<番号>/head:refs/remotes/pr/<番号>` で取り込み、`git show pr/<番号>:<パス>` で読む。変更前とのくらべは `git diff origin/<ベースのブランチ>...pr/<番号>`\n" +
      "指摘は重要度の高い順にまとめ、GitHubへの投稿はしないでください。",
    "Review this PR. Don't switch branches in the work folder (other reviews run in the same folder).\n" +
      "- Description and diff: `gh pr view <number>`, `gh pr diff <number>`\n" +
      "- Code around the changes: fetch it with `git fetch origin pull/<number>/head:refs/remotes/pr/<number>` and read it with `git show pr/<number>:<path>`. Compare with the base using `git diff origin/<base branch>...pr/<number>`\n" +
      "List findings from most to least important, and don't post anything to GitHub.",
  );
}

function pad(n: number) {
  return String(n).padStart(2, "0");
}

/** 1回だけの既定：次の正時（datetime-localの形） */
export function nextHourLocal(now = new Date()): string {
  const d = new Date(now.getTime() + 60 * 60 * 1000);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:00`;
}

export function emptyForm(taskId?: string | null, now = new Date()): AutomationForm {
  return {
    name: "",
    enabled: true,
    triggerKind: "schedule",
    scheduleType: "daily",
    time: "09:00",
    weekdays: [1, 2, 3, 4, 5],
    minutes: 60,
    at: nextHourLocal(now),
    event: "response_finished",
    fProjectId: "",
    fTaskId: taskId ?? "",
    fExit: "",
    fWaiting: 10,
    watch: "",
    ghScope: "project",
    // 既存のタスクから作るときはそのタスクを起動、それ以外はプロジェクトにタスクを作る
    actionKind: taskId ? "launch_task" : "create_task",
    aTaskId: taskId ?? "",
    aProjectId: "",
    launch: EMPTY_LAUNCH,
    prompt: "",
    ifRunning: "skip",
    message: "",
    maxPerRun: 3,
    maxPerHour: 6,
    catchUp: false,
  };
}

export function formFromAutomation(a: any): AutomationForm {
  const f = emptyForm();
  const t = a?.trigger ?? {};
  const ac = a?.action ?? {};
  const o = a?.options ?? {};
  f.name = a?.name ?? "";
  f.enabled = !!a?.enabled;
  if (t.kind === "event") {
    f.triggerKind = "event";
    f.event = t.event;
    f.fProjectId = t.filter?.projectId ?? "";
    f.fTaskId = t.filter?.taskId ?? "";
    f.fExit = t.filter?.exit ?? "";
    f.fWaiting = t.filter?.waitingMinutes ?? 10;
  } else if (t.kind === "github") {
    // 画面では「スケジュール（間隔）＋見に行くもの」
    f.triggerKind = "schedule";
    f.fTaskId = "";
    f.watch = "github_review";
    f.scheduleType = "interval";
    f.minutes = t.minutes ?? 15;
    f.ghScope = t.scope === "all" ? "all" : "project";
  } else {
    f.triggerKind = "schedule";
    f.fTaskId = "";
    const s = t.schedule ?? {};
    f.scheduleType = s.type ?? "daily";
    if (s.type === "daily") {
      f.time = s.time;
      f.weekdays = s.weekdays ?? [];
    } else if (s.type === "interval") f.minutes = s.minutes;
    else if (s.type === "once") f.at = s.at;
  }
  f.actionKind = ac.kind ?? "launch_task";
  f.aTaskId = ac.taskId ?? "";
  f.prompt = ac.prompt ?? "";
  f.ifRunning = ac.ifRunning ?? "skip";
  f.message = ac.message ?? "";
  f.aProjectId = ac.projectId ?? "";
  f.launch = launchFields(ac.launch);
  f.maxPerRun = o.maxPerRun ?? 3;
  f.maxPerHour = o.maxPerHour ?? 6;
  f.catchUp = !!o.catchUp;
  return f;
}

const orNull = (s: string) => (s.trim() === "" ? null : s.trim());

/** 保存の要求（automation_create / automation_update）。codex：作るタスクのエージェントが Codex（モデル・モードを送らない） */
export function requestFromForm(f: AutomationForm, codex = false) {
  const watching = f.triggerKind === "schedule" && f.watch === "github_review";
  const trigger = watching
      ? { kind: "github", watch: "review_requested", minutes: Math.round(Number(f.minutes)), scope: f.ghScope }
      : f.triggerKind === "schedule"
      ? {
          kind: "schedule",
          schedule:
            f.scheduleType === "daily"
              ? { type: "daily", time: f.time, weekdays: [...f.weekdays].sort((a, b) => a - b) }
              : f.scheduleType === "interval"
                ? { type: "interval", minutes: Math.round(Number(f.minutes)) }
                : { type: "once", at: f.at },
        }
      : {
          kind: "event",
          event: f.event,
          filter: {
            projectId: orNull(f.fProjectId),
            taskId: orNull(f.fTaskId),
            exit: f.event === "process_exited" ? orNull(f.fExit) : null,
            waitingMinutes: f.event === "approval_waiting" ? Math.max(0, Math.round(Number(f.fWaiting))) : null,
          },
        };
  const kinds = actionsFor(f.triggerKind, f.event, watching ? f.watch : "");
  const kind = kinds.includes(f.actionKind) ? f.actionKind : "notify";
  const action =
    kind === "create_task"
      ? { kind, projectId: f.aProjectId, prompt: f.prompt, launch: launchPatch(f.launch, codex) ?? {} }
      : kind === "launch_task"
      ? { kind, taskId: orNull(f.aTaskId), prompt: orNull(f.prompt), ifRunning: f.ifRunning }
      : kind === "send_prompt"
        ? { kind, taskId: orNull(f.aTaskId), prompt: f.prompt }
        : { kind, message: orNull(f.message) };
  return {
    name: f.name.trim(),
    enabled: f.enabled,
    trigger,
    action,
    options: { maxPerRun: Math.round(Number(f.maxPerRun)), maxPerHour: Math.round(Number(f.maxPerHour)), catchUp: f.triggerKind === "schedule" && !watching && f.catchUp },
  };
}

function fmtWeekdays(ds: number[]): string {
  const s = [...ds].sort((a, b) => a - b);
  if (s.length === 0 || s.length === 7) return tr("毎日", "Every day");
  if (s.join() === "1,2,3,4,5") return tr("平日", "Weekdays");
  if (s.join() === "6,7") return tr("土日", "Weekends");
  return s.map((d) => weekdayLabels()[d - 1]).join(tr("・", " · "));
}

function fmtMinutes(m: number): string {
  if (m % 1440 === 0) return tr(`${m / 1440}日`, `${plural(m / 1440, "day")}`);
  if (m % 60 === 0) return tr(`${m / 60}時間`, `${plural(m / 60, "hour")}`);
  return tr(`${m}分`, `${plural(m, "minute")}`);
}

export function triggerSummary(t: any, names: Record<string, string> = {}): string {
  if (!t) return "—";
  if (t.kind === "github") {
    const scope = t.scope === "all" ? tr("すべてのリポジトリ", "all repositories") : tr("プロジェクトのリポジトリ", "project repositories");
    return tr(`${fmtMinutes(t.minutes)}ごとにGitHubのレビュー依頼を確認（${scope}）`, `Every ${fmtMinutes(t.minutes)}, check GitHub review requests (${scope})`);
  }
  if (t.kind === "schedule") {
    const s = t.schedule ?? {};
    if (s.type === "daily") return `${fmtWeekdays(s.weekdays ?? [])} ${s.time}`;
    if (s.type === "interval") return tr(`${fmtMinutes(s.minutes)}ごと`, `Every ${fmtMinutes(s.minutes)}`);
    if (s.type === "once") return tr(`${String(s.at).replace("T", " ")} に1回`, `Once at ${String(s.at).replace("T", " ")}`);
    return tr("スケジュール", "Schedule");
  }
  const f = t.filter ?? {};
  let label = EVENT_LABEL[t.event as EventKind] ?? t.event;
  if (t.event === "approval_waiting" && f.waitingMinutes) label = tr(`承認待ちが${f.waitingMinutes}分続いた`, `Waiting for approval for ${plural(f.waitingMinutes, "minute")}`);
  if (t.event === "process_exited" && f.exit) label = f.exit === "success" ? tr("CLIが正常終了", "CLI exited normally") : tr("CLIが異常終了", "CLI exited abnormally");
  const scope = f.taskId ? tr(`「${names[f.taskId] ?? "タスク"}」`, `“${names[f.taskId] ?? "task"}”`) : f.projectId ? tr(`${names[f.projectId] ?? "プロジェクト"}のタスク`, `tasks in ${names[f.projectId] ?? "project"}`) : tr("すべてのタスク", "all tasks");
  return tr(`${scope}で${label}`, `${label} (${scope})`);
}

export function actionSummary(a: any, names: Record<string, string> = {}): string {
  if (!a) return "—";
  const task = a.taskId ? tr(`「${names[a.taskId] ?? "タスク"}」`, `“${names[a.taskId] ?? "task"}”`) : tr("そのタスク", "that task");
  switch (a.kind) {
    case "create_task":
      return tr(`${names[a.projectId] ?? "プロジェクト"}にタスクを作って起動`, `Create a task in ${names[a.projectId] ?? "project"} and launch`);
    case "launch_task":
      return tr(`${task}を起動`, `Launch ${task}`);
    case "send_prompt":
      return a.taskId ? tr(`${task}へ送信`, `Send to ${task}`) : tr("そのセッションへ送信", "Send to that session");
    case "notify":
      return tr("通知", "Notify");
    default:
      return a.kind;
  }
}
