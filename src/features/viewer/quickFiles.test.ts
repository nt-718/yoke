import { describe, expect, it } from "vitest";
import { fileParts, matchFile, quickFileTarget } from "./quickFiles";

describe("quickFileTarget", () => {
  it("prefers the focused pane, then the selected project", () => {
    expect(quickFileTarget("run:r1", "p1")).toBe("run:r1");
    expect(quickFileTarget(null, "p1")).toBe("project:p1");
    expect(quickFileTarget(null, "__all__")).toBeNull();
    expect(quickFileTarget(null, null)).toBeNull();
  });
});

describe("fileParts", () => {
  it("splits the name and the folder, with the outside repository first", () => {
    expect(fileParts({ place: null, path: "src/app/App.tsx" })).toEqual({ name: "App.tsx", dir: "src/app" });
    expect(fileParts({ place: null, path: "README.md" })).toEqual({ name: "README.md", dir: "" });
    expect(fileParts({ place: "api", path: "src/main.rs" })).toEqual({ name: "main.rs", dir: "api › src" });
    expect(fileParts({ place: "api", path: "README.md" })).toEqual({ name: "README.md", dir: "api" });
  });
});

describe("matchFile", () => {
  it("highlights a match in the name", () => {
    const m = matchFile("app", { place: null, path: "src/app/App.tsx" });
    expect(m?.hits).toEqual([0, 1, 2]);
  });

  it("falls back to the whole path, ranked below name matches", () => {
    const byPath = matchFile("viewer model", { place: null, path: "src/features/viewer/model.ts" });
    expect(byPath).not.toBeNull();
    expect(byPath?.hits).toEqual([]);
    const byName = matchFile("model", { place: null, path: "src/features/viewer/model.ts" });
    expect(byName!.score).toBeGreaterThan(byPath!.score);
    expect(matchFile("api main", { place: "api", path: "src/main.rs" })).not.toBeNull();
  });

  it("returns null when nothing matches", () => {
    expect(matchFile("zzz", { place: null, path: "src/app/App.tsx" })).toBeNull();
  });
});
