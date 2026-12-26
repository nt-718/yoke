import { describe, expect, it } from "vitest";
import { applyCompletion, enterAction, rankCommands, slashQuery, type SlashCommand } from "./slash";

const cmd = (name: string, extra: Partial<SlashCommand> = {}): SlashCommand => ({
  name,
  description: "",
  argumentHint: null,
  aliases: [],
  kind: "ui",
  argsSkipUi: false,
  source: "builtin",
  sourceLabel: "Claude Codeの組み込み",
  ...extra,
});

describe("スラッシュコマンドの補完", () => {
  it("先頭が / で、カーソルが最初の語にあるときだけ補完する", () => {
    expect(slashQuery("/", 1)).toBe("");
    expect(slashQuery("/mo", 3)).toBe("mo");
    expect(slashQuery("/model opus", 3)).toBe("model");
    expect(slashQuery("/model opus", 8)).toBeNull();
    expect(slashQuery("こんにちは /help", 10)).toBeNull();
    expect(slashQuery(" /help", 2)).toBeNull();
    expect(slashQuery("/help", 0)).toBeNull();
  });

  it("名前の前方一致→別名→名前空間の後ろ→部分一致→説明の順に並べる", () => {
    const list = [
      cmd("compact", { description: "会話を要約" }),
      cmd("config", { aliases: ["settings"] }),
      cmd("context"),
      cmd("engineering:code-review", { source: "plugin" }),
      cmd("code-review"),
      cmd("usage", { aliases: ["cost"] }),
      cmd("recap", { description: "要約を作る" }),
    ];
    expect(rankCommands(list, "co").map((c) => c.name)).toEqual(["compact", "config", "context", "code-review", "usage", "engineering:code-review"]);
    expect(rankCommands(list, "set").map((c) => c.name)).toEqual(["config"]);
    expect(rankCommands(list, "要約").map((c) => c.name)).toEqual(["compact", "recap"]);
    expect(rankCommands(list, "CODE-REVIEW")[0].name).toBe("code-review");
    expect(rankCommands(list, "").length).toBe(list.length);
    expect(rankCommands(list, "zzz")).toEqual([]);
  });

  it("補完すると最初の語を置き換え、入力済みの引数は残す", () => {
    expect(applyCompletion("/mo", cmd("model"))).toBe("/model ");
    expect(applyCompletion("/mo opus", cmd("model"))).toBe("/model opus");
    expect(applyCompletion("/", cmd("help"))).toBe("/help ");
  });

  it("Enter：引数のないものは補完して送る、引数を取るものは補完だけ、入力済みなら送る", () => {
    expect(enterAction("he", cmd("help"))).toBe("complete-send");
    expect(enterAction("mo", cmd("model", { argumentHint: "[model]" }))).toBe("complete");
    expect(enterAction("model", cmd("model", { argumentHint: "[model]" }))).toBe("send");
  });
});
