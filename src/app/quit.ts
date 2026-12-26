// 終了確認（DEC-20261129-quit-confirmation）の文言。失うもの（稼働中のAIのセッション・未保存のエディタ・実行中のコマンド・画面の下書き）に合わせる。
import { ADAPTER } from "../shared/format";
import { tr } from "../shared/i18n";

export interface QuitBlocker {
  kind: "session" | "editor" | "shell";
  id: string;
  label?: string | null;
  adapter?: string | null;
  /** シェルの前面のコマンド、エディタの状態 */
  foreground?: string | null;
  /** エディタの未保存のファイル数。null は確かめられない */
  unsaved?: number | null;
}

/** 一覧の1行（名前と、失う理由） */
export function blockerText(b: QuitBlocker): { name: string; reason: string } {
  const label = b.label || tr("名前不明", "Unknown name");
  if (b.kind === "session") return { name: tr(`${b.adapter ? (ADAPTER[b.adapter] ?? b.adapter) : "CLI"}：${label}`, `${b.adapter ? (ADAPTER[b.adapter] ?? b.adapter) : "CLI"}: ${label}`), reason: tr("稼働中", "Running") };
  if (b.kind === "editor") return { name: tr(`エディタ：${label}`, `Editor: ${label}`), reason: b.foreground || tr("未保存か確認できません", "Can't tell whether files are unsaved") };
  return { name: tr(`シェル：${label}`, `Shell: ${label}`), reason: b.foreground ? tr(`${b.foreground} を実行中`, `Running ${b.foreground}`) : tr("実行中か確認できません", "Can't tell whether it is busy") };
}

export function quitText(blockers: QuitBlocker[], drafts: number): { title: string; leads: string[]; keep: string; quit: string; careful: boolean } {
  const has = (k: QuitBlocker["kind"]) => blockers.some((b) => b.kind === k);
  const session = has("session");
  const shell = has("shell") || blockers.some((b) => b.kind === "editor" && b.unsaved === 0);
  // エディタは、未保存がある・確かめられないものだけを「編集を失う」とする（端末のコマンドだけなら実行中のコマンド）
  const editor = blockers.some((b) => b.kind === "editor" && b.unsaved !== 0);
  const knownUnsaved = drafts > 0 || blockers.some((b) => b.kind === "editor" && (b.unsaved ?? 0) > 0);
  const leads: string[] = [];
  if (session) leads.push(tr("稼働中のセッションは停止します（Claude Codeは resume できる場合があります）。", "Running sessions will stop (you may be able to resume Claude Code sessions)."));
  if (shell) leads.push(tr("実行中のコマンドは止まります。", "Running commands will stop."));
  if (editor) leads.push(tr("エディタで保存していない編集は失われます。", "Unsaved changes in the editor will be lost."));
  const loses = editor || drafts > 0;
  const quit =
    loses && (session || shell)
      ? tr("保存せず、停止して終了", "Stop and Quit Without Saving")
      : loses
        ? tr("保存せずに終了", "Quit Without Saving")
        : session && shell
          ? tr("停止して終了", "Stop and Quit")
          : session
            ? tr("セッションを停止して終了", "Stop Sessions and Quit")
            : shell
              ? tr("コマンドを止めて終了", "Stop Commands and Quit")
              : tr("終了", "Quit");
  return {
    title: knownUnsaved ? tr("保存していない編集があります", "You have unsaved changes") : tr("yokeを終了しますか？", "Quit yoke?"),
    leads,
    keep: tr("ウィンドウを閉じる", "Close Window"),
    quit,
    // 失う編集がある。終了ではなくキャンセルを目立たせる
    careful: loses,
  };
}
