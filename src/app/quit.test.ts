import { describe, expect, it } from "vitest";
import { blockerText, quitText, type QuitBlocker } from "./quit";

const session: QuitBlocker = { kind: "session", id: "run_1", label: "ログイン修正", adapter: "claude_code" };
const shell: QuitBlocker = { kind: "shell", id: "sh_1", label: "yoke · main", foreground: "npm" };
const editor: QuitBlocker = { kind: "editor", id: "sh_2", label: "yoke · main", foreground: "未保存のファイル 2件", unsaved: 2 };
const unknownEditor: QuitBlocker = { kind: "editor", id: "sh_3", label: "yoke · main", foreground: "vim（未保存か確認できません）", unsaved: null };

describe("終了確認（DEC-20261129-quit-confirmation）", () => {
  it("理由を添える", () => {
    expect(blockerText(session)).toEqual({ name: "Claude Code：ログイン修正", reason: "稼働中" });
    expect(blockerText(shell)).toEqual({ name: "シェル：yoke · main", reason: "npm を実行中" });
    expect(blockerText(editor).reason).toBe("未保存のファイル 2件");
    expect(blockerText({ kind: "shell", id: "x" })).toEqual({ name: "シェル：名前不明", reason: "実行中か確認できません" });
    expect(blockerText({ kind: "session", id: "x" }).name).toBe("CLI：名前不明");
  });
  it("失うものに合わせて文言を変える", () => {
    expect(quitText([session], 0).quit).toBe("セッションを停止して終了");
    expect(quitText([shell], 0).quit).toBe("コマンドを止めて終了");
    expect(quitText([session, shell], 0).quit).toBe("停止して終了");
    expect(quitText([editor], 0)).toMatchObject({ title: "保存していない編集があります", quit: "保存せずに終了" });
    expect(quitText([unknownEditor], 0)).toMatchObject({ title: "yokeを終了しますか？", quit: "保存せずに終了" });
    expect(quitText([{ ...editor, unsaved: 0, foreground: "端末で実行中のコマンド 1件" }], 0)).toMatchObject({ title: "yokeを終了しますか？", quit: "コマンドを止めて終了" });
    expect(quitText([editor, session], 0).quit).toBe("保存せず、停止して終了");
    expect(quitText([], 1)).toMatchObject({ title: "保存していない編集があります", quit: "保存せずに終了", leads: [] });
  });
  it("Claude Code の再開はセッションがあるときだけ触れる", () => {
    expect(quitText([editor, shell], 0).leads.join()).not.toContain("resume");
    expect(quitText([session], 0).leads.join()).toContain("resume");
  });
});
