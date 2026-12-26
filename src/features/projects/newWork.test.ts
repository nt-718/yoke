import { beforeEach, describe, expect, it, vi } from "vitest";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { NewWork } from "./NewWork";
import { EMPTY_NEW_WORK, useNewWorkDraft } from "./newWorkStore";
import { setLang } from "../../shared/i18n";

const fixture = vi.hoisted(() => ({ project: {} as any }));
vi.mock("../../app/navigation/store", () => ({ useUi: () => ({ navigate: vi.fn(), toast: vi.fn(), requestLaunch: vi.fn() }) }));
vi.mock("./ProjectRepos", () => ({ StartFromFolder: () => null }));
vi.mock("../../shared/api/useQuery", () => ({
  useQuery: (entities: string[], _fetcher: unknown, deps: unknown[]) => ({
    data: entities.includes("profiles") ? []
      : entities.includes("settings") ? {}
      : entities.includes("projects") ? deps.length ? fixture.project : [fixture.project]
      : { local: ["main"], remote: [], defaultBase: "main" },
    error: null, loading: false, reload: vi.fn(),
  }),
}));

beforeEach(() => {
  setLang("ja");
  fixture.project = { id: "p", displayName: "Project", repos: [{ repo: "app" }], homeUnit: null };
  useNewWorkDraft.getState().save({ ...EMPTY_NEW_WORK, projectId: "p", chosen: ["app"], title: "調査する", showDetails: true });
});

const render = (initial?: Parameters<typeof NewWork>[0]["initial"]) => renderToStaticMarkup(createElement(NewWork, { projectId: "p", initial, onClose: vi.fn() }));
const action = (html: string, name: string) => {
  const block = html.split("</button>").find(part => part.endsWith(name));
  expect(block, name).toBeDefined();
  const button = block!.slice(block!.lastIndexOf("<button"));
  return button.slice(0, button.indexOf(">") + 1);
};

describe("共通のタスク作成画面", () => {
  it("作業場所を後で選ぶなら、リポジトリ未選択でもタスクだけを作成できる", () => {
    fixture.project.repos.push({ repo: "other" });
    useNewWorkDraft.getState().save({ ...useNewWorkDraft.getState().draft!, chosen: [], deferWorkspace: true });
    const html = render();
    expect(action(html, "作成")).not.toContain("disabled");
    expect(action(html, "開始")).not.toContain("disabled");
    expect(html).toContain("作業場所は開始時に選ぶ");
    expect(html).not.toContain('list="newwork-branches"');
    expect(html).not.toContain("リポジトリ未選択");
    expect(action(html, "追加")).toContain("disabled");
  });

  it("リポジトリがないプロジェクトでも、名前だけで先にタスクを登録できる", () => {
    fixture.project.repos = [];
    useNewWorkDraft.getState().save({ ...useNewWorkDraft.getState().draft!, chosen: [] });
    const html = render();
    expect(action(html, "作成")).not.toContain("disabled");
    expect(html).toContain("作業場所は開始時に選ぶ");
    expect(html).not.toContain('list="newwork-branches"');
  });

  it("作業フォルダを作る場合は、複数リポジトリからの選択を求める", () => {
    fixture.project.repos.push({ repo: "other" });
    useNewWorkDraft.getState().save({ ...useNewWorkDraft.getState().draft!, chosen: [], newFolder: true });
    const html = render();
    expect(action(html, "作成")).toContain("disabled");
    expect(html).toContain("リポジトリ未選択");
  });

  it("資料を選んでいるときは、作業場所を後回しにして添付を失わない", () => {
    useNewWorkDraft.getState().save({ ...useNewWorkDraft.getState().draft!, docs: [{ pickId: "d", name: "spec.md", size: 50, displayPath: "~/spec.md" }] });
    const html = render();
    expect(html.match(/<option[^>]*value="later"[^>]*>/)?.[0]).toContain("disabled");
    expect(html).toContain("spec.md");
  });

  it("プロジェクトの切り替え中は、前の作業場所を使って作らない", () => {
    fixture.project.id = "previous-project";
    expect(action(render(), "作成")).toContain("disabled");
  });

  it("課題・変更案は指定されたブランチを使い、先にあった書きかけを上書きしない", () => {
    const kept = { ...useNewWorkDraft.getState().draft!, objective: "書きかけ", deferWorkspace: true };
    useNewWorkDraft.getState().save(kept);
    const html = render({ repos: ["app"], title: "課題の修正", objective: "課題からの依頼", branch: "fix/issue", base: "main", issues: ["APP-1"] });
    expect(html).toContain('value="fix/issue"');
    expect(html).toContain("課題からの依頼");
    expect(html).not.toContain("作業場所は開始時に選ぶ");
    expect(useNewWorkDraft.getState().draft).toBe(kept);
  });
});
