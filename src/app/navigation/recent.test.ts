import { describe, expect, it } from "vitest";
import { orderByRecent, pushRecent, recentTieBreak, routeKey } from "./recent";

describe("最近開いたもの", () => {
  it("先頭に入れて重複を外し、上限で切る", () => {
    expect(pushRecent(["a", "b", "c"], "b")).toEqual(["b", "a", "c"]);
    expect(pushRecent(["a", "b"], "c", 2)).toEqual(["c", "a"]);
    expect(routeKey({ screen: "task", id: "t1" })).toBe("task:t1");
    expect(routeKey({ screen: "usage" })).toBe("usage:");
  });
  it("お気に入り → 最近開いた順 → 元の順に並べる", () => {
    const items = [
      { label: "画面", go: { screen: "usage" } },
      { label: "s1", go: { screen: "session", id: "r1" } },
      { label: "t1", go: { screen: "task", id: "t1" } },
      { label: "fav", go: { screen: "task", id: "t2" }, fav: true },
      { label: "cmd" },
    ];
    expect(orderByRecent(items, ["task:t1", "session:r1"]).map((x) => x.label)).toEqual(["fav", "t1", "s1", "画面", "cmd"]);
    const tie = recentTieBreak<(typeof items)[number]>(["session:r1"]);
    expect([items[0], items[1]].sort(tie).map((x) => x.label)).toEqual(["s1", "画面"]);
  });
});
