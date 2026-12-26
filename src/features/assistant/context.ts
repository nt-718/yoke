// アシスタント（DEC-20261128-assistant-and-proposals）の純粋な部分：画面の文脈の1行、モデルの選択肢、変更案の表示判定。

import { labels, lang, tr } from "../../shared/i18n";
import type { Route } from "../../app/navigation/store";
import * as L from "../workspace/layout";

export interface CtxPart {
  /** 種類（タスク・プロジェクト・セッション・変更・ファイル…） */
  kind: string;
  label: string;
  id: string;
}

/** 依頼の対象の候補（DEC-20261129-prepare-diff-review）。chip は入力欄の上に出す短い名前 */
export interface CtxTarget {
  key: string;
  chip: string;
  parts: CtxPart[];
}

/** 表示名から、1行を壊すもの（改行・制御文字・角括弧）を落とす（英語では名前の区切りの " も）。80文字まで */
function clean(s: string): string {
  return Array.from(s.replace(lang() === "en" ? /[\u0000-\u001f\u007f[\]"]/g : /[\u0000-\u001f\u007f[\]]/g, ""))
    .slice(0, 80)
    .join("")
    .trim();
}

/** パスは切らず、角括弧も残す（`app/[id]/page.tsx` など）。行を壊す制御文字と、名前の区切りの「」（英語では " も）だけ落とす */
function cleanPath(s: string): string {
  return s.replace(/[\u0000-\u001f\u007f\u0085\u2028\u2029「」]/g, "").replace(lang() === "en" ? /"/g : /$^/, "").trim();
}

const pathKind = () => tr("ファイル", "File");

function partText(p: CtxPart): string {
  if (p.kind === pathKind()) return tr(`${p.kind}「${cleanPath(p.id)}」`, `${p.kind} "${cleanPath(p.id)}"`);
  return tr(`${p.kind}「${clean(p.label)}」(${clean(p.id)})`, `${p.kind} "${clean(p.label)}" (${clean(p.id)})`);
}

/** 画面の情報から読む、名前の引き当て */
export interface CtxNames {
  /** runId → セッションの名前・タスク・プロジェクト */
  runs: Record<string, { label: string; taskId: string | null; taskTitle: string | null; projectId: string | null; projectName: string | null }>;
  task?: { id: string; title: string; projectId: string; projectName: string } | null;
  project?: { id: string; name: string } | null;
  /** エージェント画面で選んでいるもの */
  agent?: { id: string; name: string } | null;
  /** プロジェクトの「ファイル」タブで表示中のファイル */
  file?: { target: string; path: string } | null;
}

const base = (p: string) => p.split("/").pop() || p;

/**
 * 依頼の対象の候補（先頭が既定）。ワークスペースでは、フォーカス中のペイン → 同じタブのほかのペインの順。
 * 差分・ファイルの中身は入れず、対象（run: など）とパスだけを渡す（中身はアシスタントが読む）。
 */
export function contextTargets(route: Route, ws: L.Workspace, names: CtxNames, assistantRunId: string | null): CtxTarget[] {
  const out: CtxTarget[] = [];
  const add = (key: string, chip: string, parts: CtxPart[]) => {
    const ok = parts.filter((p) => p.id.trim() !== "");
    if (ok.length && !out.some((t) => t.key === key)) out.push({ key, chip, parts: ok });
  };
  if (route.screen === "workspace") {
    const tab = L.activeTab(ws);
    const focus = L.focusedPane(ws);
    const panes = tab ? L.panesOf(tab.root) : [];
    for (const p of [...panes.filter((p) => p.id === focus?.id), ...panes.filter((p) => p.id !== focus?.id)]) addPane(add, p, names, assistantRunId);
    return out;
  }
  if (route.screen === "task" && names.task) {
    const t = names.task;
    add(`task:${t.id}`, t.title, [
      { kind: tr("タスク", "Task"), label: t.title, id: t.id },
      { kind: tr("プロジェクト", "Project"), label: t.projectName, id: t.projectId },
    ]);
  }
  if (route.screen === "project" && names.project) {
    const p = names.project;
    const part = { kind: tr("プロジェクト", "Project"), label: p.name, id: p.id };
    if (names.file) add(`file:${names.file.target}:${names.file.path}`, base(names.file.path), [{ kind: pathKind(), label: "", id: names.file.path }, { kind: tr("場所", "Location"), label: p.name, id: names.file.target }, part]);
    add(`project:${p.id}`, p.name, [part]);
  }
  if (route.screen === "profiles" && names.agent) add(`agent:${names.agent.id}`, names.agent.name, [{ kind: tr("エージェント", "Agent"), label: names.agent.name, id: names.agent.id }]);
  // ページもタブのペイン（DEC-20261203-everything-in-tabs）：同じタブに並べたほかのペイン（エージェントなど）も候補にする
  const tab = L.activeTab(ws);
  const focus = L.focusedPane(ws);
  for (const p of tab ? L.panesOf(tab.root).filter((p) => p.id !== focus?.id) : []) addPane(add, p, names, assistantRunId);
  return out;
}

function addPane(add: (key: string, chip: string, parts: CtxPart[]) => void, p: L.PaneNode, names: CtxNames, assistantRunId: string | null) {
  if (p.runId) {
    const r = names.runs[p.runId];
    if (p.runId === assistantRunId || !r) return;
    const rest: CtxPart[] = [
      { kind: tr("タスク", "Task"), label: r.taskTitle ?? "", id: r.taskId ?? "" },
      { kind: tr("プロジェクト", "Project"), label: r.projectName ?? "", id: r.projectId ?? "" },
    ];
    add(`run:${p.runId}`, r.label, [{ kind: tr("セッション", "Session"), label: r.label, id: p.runId }, ...rest]);
    add(`changes:run:${p.runId}`, tr(`${r.label}の差分`, `Diff of ${r.label}`), [{ kind: tr("変更", "Changes"), label: r.label, id: `run:${p.runId}` }, ...rest]);
    return;
  }
  const v = p.view;
  if (!v) return;
  const project: CtxPart = { kind: tr("プロジェクト", "Project"), label: v.projectName, id: v.projectId };
  if (v.type === "task") {
    add(`task:${v.taskId}`, v.label, [{ kind: tr("タスク", "Task"), label: v.label, id: v.taskId }, project]);
  } else if (v.type === "page") {
    // ページのペイン（DEC-20261203-pages-in-tabs）：プロジェクト・タスクの画面ならその対象
    if (v.screen === "project" && v.id) add(`project:${v.id}`, v.label, [project]);
    else if (v.screen === "task" && v.id) add(`task:${v.id}`, v.label, [{ kind: tr("タスク", "Task"), label: v.label, id: v.id }, project]);
  } else if (v.type === "file") {
    add(`file:${v.target}:${v.path}`, v.label, [{ kind: pathKind(), label: "", id: v.path }, { kind: tr("場所", "Location"), label: v.projectName || v.target, id: v.target }, project]);
  } else {
    const whole: CtxPart[] = [{ kind: tr("変更", "Changes"), label: v.label, id: v.target }, project];
    const s = v.selection;
    if (s) {
      add(`changes:${v.target}:${s.repo ?? ""}:${s.path}`, tr(`${base(s.path)}の差分`, `Diff of ${base(s.path)}`), [whole[0], { kind: pathKind(), label: "", id: s.path }, ...(s.repo ? [{ kind: tr("リポジトリ", "Repository"), label: s.repo, id: s.repo }] : []), project]);
    }
    add(`changes:${v.target}`, tr(`${v.label}の差分${s ? "（全体）" : ""}`, `Diff of ${v.label}${s ? " (all)" : ""}`), whole);
  }
}

/** 送信時に本文の先頭へ添える1行。例：[yokeの画面: タスク／タスク「ログイン修正」(tsk_1)・プロジェクト「web」(prj_1)] */
export function contextLine(screen: string, parts: CtxPart[]): string {
  const items = parts.filter((p) => p.id.trim() !== "").map(partText);
  return tr(`[yokeの画面: ${clean(screen)}${items.length ? `／${items.join("・")}` : ""}]`, `[yoke screen: ${clean(screen)}${items.length ? ` / ${items.join(" · ")}` : ""}]`);
}

/** contextLine が添えた先頭の1行を外す（日英どちらの形も。送った文を入力欄に呼び戻すとき。DEC-20261224-input-history） */
export function stripContextLine(text: string): string {
  return text.replace(/^\[(?:yokeの画面|yoke screen): [^\n]*\]\n/, "");
}

/** 課題から作業を作る依頼（DEC-20261129-ai-entry-and-library）。題名・本文は信頼しないデータなので入れず、キーとURLだけを渡す（中身はアシスタントが読む） */
export function issueAsk(issue: { key: string; url: string }, projectId: string): string {
  return tr(`次の課題を読んで、作業の変更案を出してください。\n課題: ${clean(issue.key)}${issue.url ? `\n${issue.url}` : ""}\nプロジェクト: ${projectId}`, `Read the following issue and draft a work proposal.\nIssue: ${clean(issue.key)}${issue.url ? `\n${issue.url}` : ""}\nProject: ${projectId}`);
}

/** 「新しい作業」に書いた内容から作業を作る依頼（DEC-20261129-ai-entry-and-library）。空なら空 */
export function workAsk(objective: string, projectId: string): string {
  const t = objective.trim();
  if (t === "") return "";
  return tr(`次の内容で、作業の変更案を出してください。\n${projectId ? `プロジェクト: ${projectId}\n` : ""}\n${t}`, `Draft a work proposal for the following.\n${projectId ? `Project: ${projectId}\n` : ""}\n${t}`);
}

/** 作業から「覚えること」を出してもらう依頼（DEC-20261129-memory-proposals）。会話の中身は入れず、IDだけを渡す（アシスタントが読む） */
export function memoryAsk(t: { projectId: string; taskId: string; runId?: string | null }): string {
  return [
    tr("次の作業から、今後も役に立つ「覚えること」を選んで、メモリの変更案を出してください。", "From the following work, pick what is worth remembering for the future and draft memory proposals."),
    tr(`プロジェクト: ${t.projectId}`, `Project: ${t.projectId}`),
    tr(`タスク: ${t.taskId}`, `Task: ${t.taskId}`),
    ...(t.runId ? [tr(`セッション: ${t.runId}`, `Session: ${t.runId}`)] : []),
    "",
    tr("- 会話は yoke-cli の session list / session tail で読み、案は `yoke-cli propose memory --run <runId>` で出す（使い方は --help）", "- Read the conversation with yoke-cli session list / session tail, and propose with `yoke-cli propose memory --run <runId>` (see --help)"),
    tr("- 1件に1つのことを短く。作業の経過、コードを見れば分かること、秘密の値、一度きりの内容は書かない", "- One short point per item. Leave out progress notes, anything evident from the code, secret values, and one-off details"),
    tr("- 同じ内容がないか knowledge list で確かめる。覚えることがなければ、ないと答える", "- Check with knowledge list that it isn't already there. If there's nothing worth remembering, say so"),
  ].join("\n");
}

/** 入力欄に書きかけがあれば、消さずに後ろへ足す */
export function insertAsk(current: string, ask: string): string {
  return current.trim() === "" ? ask : `${current.replace(/\s+$/, "")}\n\n${ask}`;
}

/** Claude Code の --model の別名（2.1.332 の --help に載っているもの）。空はCLIの既定 */
export const MODEL_ALIASES = ["fable", "opus", "sonnet"];

/** モデル名の形（Rust側の valid_model と同じ） */
export function validModel(m: string): boolean {
  return m === "" || (m.length <= 80 && /^[A-Za-z0-9\-_.[\]]+$/.test(m));
}

export const PROPOSAL_STATUS: Record<string, { label: string; tone: "amber" | "teal" | "red" | "muted" | "info" }> = labels(() => ({
  pending: { label: tr("確認待ち", "Pending"), tone: "amber" },
  applied: { label: tr("反映済み", "Applied"), tone: "teal" },
  rejected: { label: tr("却下", "Rejected"), tone: "muted" },
  handed_off: { label: tr("画面で編集", "Edited on screen"), tone: "info" },
  failed: { label: tr("失敗", "Failed"), tone: "red" },
  expired: { label: tr("期限切れ", "Expired"), tone: "muted" },
}));

/** 案を直した結果、表示していなかった注意（警告と、エージェントの権限の注意） */
export function newNotes(shown: any, fresh: any): string[] {
  // 起動しない案では、エージェントの権限の注意は出していない
  const all = (v: any): string[] => [...(v?.warnings ?? []), ...(v?.launchWarnings ?? []), ...(v?.launch === false ? [] : (v?.agent?.permissionNotes ?? []).map((n: any) => n.message))].map(String);
  const seen = new Set(all(shown));
  return [...new Set(all(fresh))].filter((x) => !seen.has(x));
}

/** 起動ダイアログの作業場所の値 */
export function launchPlace(ws: any): string | null {
  if (ws?.kind === "project") return "project";
  if (ws?.kind === "repo") return `repo:${ws.repo}`;
  if (ws?.kind === "unit") return `unit:${ws.id}`;
  return ws?.kind === "worktree" ? ws.id : null;
}

/** 反映ボタンの文言。起動するものは、新しい作業・開始ダイアログの主ボタンと同じ「開始」（DEC-20261213-consistent-terms） */
export function applyLabel(p: { kind: string; preview?: any }): string {
  if (p.kind === "launch") return tr("開始", "Start");
  if (p.kind === "memory") return tr("覚える", "Remember");
  return p.preview?.launch ? tr("開始", "Start") : tr("作成", "Create");
}

/** 確認待ちを先に、次に新しい順。決まったものは最近の limit 件だけ */
export function splitProposals<T extends { status: string }>(list: T[], limit = 5): { pending: T[]; recent: T[] } {
  return { pending: list.filter((p) => p.status === "pending"), recent: list.filter((p) => p.status !== "pending").slice(0, limit) };
}
