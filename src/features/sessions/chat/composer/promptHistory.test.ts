import { describe, expect, it } from "vitest";
import { activeRecall, addSent, promptHistory, recallDirection, stepRecall, type LogItem, type Recall, type SentPrompt } from "./promptHistory";

const user = (text: string, ts: string | null = null): LogItem => ({ kind: "user", ts, text });
const key = (k: string, over = {}) => ({ key: k, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...over });

describe("promptHistory", () => {
  it("人の指示とコマンドだけを古い順に出す", () => {
    const items: LogItem[] = [user("一"), { kind: "assistant", ts: null, text: "返答" }, { kind: "system", ts: null, text: "/model opus", cmd: "/model" }, { kind: "system", ts: null, text: "中断" }, user("二")];
    expect(promptHistory(items, [])).toEqual(["一", "/model opus", "二"]);
  });
  it("同じ文は新しいほうだけを残す", () => {
    expect(promptHistory([user("続けて"), user("二"), user("続けて")], [])).toEqual(["二", "続けて"]);
  });
  it("添付の指名と画面の文脈の行を外す", () => {
    const att = `@"/x/attachments/run_1/att_${"0".repeat(32)}/a.csv" `;
    expect(promptHistory([user(`${att}[yokeの画面: タスク]\n直して`), user(att)], [])).toEqual(["直して"]);
  });
  it("圧縮の引き継ぎ文と、末尾が省略された長い文は出さない", () => {
    expect(promptHistory([user("This session is being continued from a previous conversation that ran out of context."), user("あ".repeat(40_001)), user("一")], [])).toEqual(["一"]);
  });
  it("まだ会話ログにない送った文も、時刻の順に入る", () => {
    const sent: SentPrompt[] = [{ text: "/help", full: "/help", at: Date.parse("2026-01-01T00:01:00Z") }, { text: "三", full: "三", at: Date.parse("2026-01-01T00:03:00Z") }];
    expect(promptHistory([user("一", "2026-01-01T00:00:00Z"), user("二", "2026-01-01T00:02:00Z")], sent)).toEqual(["一", "/help", "二", "三"]);
  });
  it("コメントを添えて送った文は、書いた文だけに戻す（コメントだけなら出さない）", () => {
    const sent: SentPrompt[] = [{ text: "直して", full: "コメント\n\n直して", at: 1 }, { text: "", full: "コメントだけ", at: 2 }];
    expect(promptHistory([user("コメント\n\n直して"), user("コメントだけ")], sent)).toEqual(["直して"]);
  });
  it("送った文は100件まで覚える", () => {
    let list: SentPrompt[] = [];
    for (let i = 0; i < 105; i++) list = addSent(list, { text: `${i}`, full: `${i}`, at: i });
    expect(list).toHaveLength(100);
    expect(list[0].text).toBe("5");
  });
});

describe("recallDirection", () => {
  it("↑ は文の先頭か、呼び戻した直後の末尾で効く", () => {
    expect(recallDirection(key("ArrowUp"), "", 0, 0, false)).toBe("older");
    expect(recallDirection(key("ArrowUp"), "書きかけ", 0, 0, false)).toBe("older");
    expect(recallDirection(key("ArrowUp"), "書きかけ", 4, 4, false)).toBeNull();
    expect(recallDirection(key("ArrowUp"), "a\nb", 3, 3, true)).toBe("older");
    expect(recallDirection(key("ArrowUp"), "a\nb", 2, 2, true)).toBeNull();
  });
  it("↓ は呼び戻した直後だけ。修飾キー・選択中は使わない", () => {
    expect(recallDirection(key("ArrowDown"), "", 0, 0, false)).toBeNull();
    expect(recallDirection(key("ArrowDown"), "ab", 2, 2, true)).toBe("newer");
    expect(recallDirection(key("ArrowUp", { shiftKey: true }), "", 0, 0, false)).toBeNull();
    expect(recallDirection(key("ArrowUp"), "ab", 0, 2, true)).toBeNull();
  });
});

describe("stepRecall", () => {
  const history = () => ["一", "二"];
  it("古いほうへたどり、↓ で戻ると書きかけになる", () => {
    const a = stepRecall(null, "older", "書きかけ", history)!;
    expect(a.text).toBe("二");
    const b = stepRecall(a.recall, "older", a.text, history)!;
    expect(b.text).toBe("一");
    expect(stepRecall(b.recall, "older", b.text, history)).toBeNull();
    const c = stepRecall(b.recall, "newer", b.text, history)!;
    expect(c.text).toBe("二");
    expect(stepRecall(c.recall, "newer", c.text, history)).toEqual({ text: "書きかけ", recall: null });
  });
  it("履歴がなければ動かない。今の欄と同じ文は飛ばす", () => {
    expect(stepRecall(null, "older", "", () => [])).toBeNull();
    expect(stepRecall(null, "older", "二", history)?.text).toBe("一");
  });
  it("書き換えたら、呼び戻しの途中ではなくなる", () => {
    const r: Recall = { entries: ["一"], index: 0, draft: "" };
    expect(activeRecall(r, "一")).toBe(r);
    expect(activeRecall(r, "一。")).toBeNull();
    expect(activeRecall(undefined, "")).toBeNull();
  });
});
