// 課題（DEC-20261127-issues-in-app）：プロジェクトのGitHubリポジトリ（gh）と、設定したBacklogのプロジェクトの課題・PRを読む。
// 取得だけで課題の更新はしない。本文は信頼しない表示データ（MarkdownのHTMLは描画しない）。
// 「この課題で作業を始める」で「新しい作業」に課題の参照を入れて開く（DEC-20261127-start-from-issue）。
import { useEffect, useMemo, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { notifyOnFail } from "../../shared/notify";
import { useViewState } from "../../shared/drafts";
import { useUi } from "../../app/navigation/store";
import { useQuery } from "../../shared/api/useQuery";
import { Button, Card, Empty, ErrorBox, Markdown, Pill, Spinner } from "../../shared/ui";
import { fmtRelative } from "../../shared/format";
import { issueAsk } from "../assistant/context";
import { useAssistant } from "../assistant/store";
import { issueNewWork, parseBacklogKeys } from "./issueView";
import { tr } from "../../shared/i18n";

type Source = "github" | "backlog";

export function IssuesPanel({ projectId }: { projectId: string }) {
  const toast = useUi((s) => s.toast);
  const openNewWork = useUi((s) => s.openNewWork);
  const src = useQuery<any>(["settings"], () => call("issue_sources", { projectId }), [projectId]);
  const [source, setSource] = useState<Source>("github");
  const [repo, setRepo] = useState("");
  const [bProject, setBProject] = useState("");
  const [pr, setPr] = useState(false);
  const [state, setState] = useState<"open" | "closed" | "all">("open");
  const [mine, setMine] = useState(false);
  const [query, setQuery] = useState("");
  const [applied, setApplied] = useState("");
  const [sel, setSel] = useState<string | null>(null);
  // 画面の操作（DEC-20261129-assistant-screen-control）で開いた課題。一覧にない課題も表示する。一覧で選ぶと外れる
  const [pinned, setPinned] = useViewState<{ key: string; title: string; url: string } | null>(`project.${projectId}.issues.open`, null);
  const [keysText, setKeysText] = useState<string | null>(null);
  const s = src.data;
  const ghRepos: string[] = s?.github?.repos ?? [];
  const bKeys: string[] = s?.backlog?.projects ?? [];
  // 取得元・対象の既定（GitHubのリポジトリがなければBacklog）
  useEffect(() => {
    if (!s) return;
    if (!repo && ghRepos.length) setRepo(ghRepos[0]);
    if (!bProject && bKeys.length) setBProject(bKeys[0]);
    if (ghRepos.length === 0 && bKeys.length > 0) setSource("backlog");
  }, [s]); // eslint-disable-line react-hooks/exhaustive-deps
  const target = source === "github" ? repo : bProject;
  const list = useQuery<any>(
    [],
    () =>
      target
        ? call("issue_list", { projectId, request: { source, repo: source === "github" ? repo : null, project: source === "backlog" ? bProject : null, pr: source === "github" && pr, state, mine, query: applied } })
        : Promise.resolve(null),
    [projectId, source, target, pr, state, mine, applied],
  );
  useEffect(() => setSel(null), [source, target, pr]);
  const items: any[] = list.data?.items ?? [];
  const related = list.data?.related ?? {};
  const selected = useMemo(() => {
    const key = pinned?.key ?? sel;
    return items.find((i) => i.key === key) ?? (pinned ? { ...pinned, labels: [], assignees: [] } : null);
  }, [items, sel, pinned]);

  if (src.error) return <ErrorBox error={src.error} onRetry={src.reload} />;
  if (!s) return <Spinner />;
  if (s.demo) return <Empty title={tr("デモでは使えません", "Not available in demo mode")} />;
  const loadShellEnv = async () => {
    try {
      const r = await call<any>("ai_work_load_shell_env");
      toast(r.found?.BACKLOG_API_KEY ? "success" : "info", r.found?.BACKLOG_API_KEY ? tr("シェルの設定から BACKLOG_API_KEY を読み込みました（このアプリの実行中だけ使います）", "Loaded BACKLOG_API_KEY from your shell settings (used only while this app is running)") : tr("シェルの設定に BACKLOG_API_KEY が見つかりませんでした", "BACKLOG_API_KEY was not found in your shell settings"));
      src.reload();
      list.reload();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const saveKeys = async () => {
    try {
      const keys = parseBacklogKeys(keysText ?? "");
      await call("issue_set_backlog_projects", { projectId, keys });
      setKeysText(null);
      if (keys.length) setBProject(keys[0]);
      src.reload();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  return (
    <div className="issues">
      <Card>
        <div className="row row-wrap issues-filters">
          <div className="seg" role="radiogroup" aria-label={tr("取得元", "Source")}>
            <button role="radio" aria-checked={source === "github"} className={`seg-item ${source === "github" ? "on" : ""}`} onClick={() => setSource("github")}>
              GitHub
            </button>
            <button role="radio" aria-checked={source === "backlog"} className={`seg-item ${source === "backlog" ? "on" : ""}`} onClick={() => setSource("backlog")}>
              Backlog
            </button>
          </div>
          {source === "github" ? (
            <>
              <select value={repo} onChange={(e) => setRepo(e.target.value)} aria-label={tr("リポジトリ", "Repository")} disabled={ghRepos.length === 0}>
                {ghRepos.length === 0 && <option value="">{tr("なし", "None")}</option>}
                {ghRepos.map((r) => (
                  <option key={r} value={r}>
                    {r}
                  </option>
                ))}
              </select>
              <div className="seg" role="radiogroup" aria-label={tr("種類", "Type")}>
                <button role="radio" aria-checked={!pr} className={`seg-item ${!pr ? "on" : ""}`} onClick={() => setPr(false)}>
                  issue
                </button>
                <button role="radio" aria-checked={pr} className={`seg-item ${pr ? "on" : ""}`} onClick={() => setPr(true)}>
                  PR
                </button>
              </div>
            </>
          ) : (
            <>
              <select value={bProject} onChange={(e) => setBProject(e.target.value)} aria-label={tr("Backlogのプロジェクト", "Backlog project")} disabled={bKeys.length === 0}>
                {bKeys.length === 0 && <option value="">{tr("未設定", "Not set")}</option>}
                {bKeys.map((k) => (
                  <option key={k} value={k}>
                    {k}
                  </option>
                ))}
              </select>
              <Button size="sm" onClick={() => setKeysText(keysText === null ? bKeys.join(", ") : null)}>
                {tr("キー", "Keys")}
              </Button>
            </>
          )}
          <select value={state} onChange={(e) => setState(e.target.value as any)} aria-label={tr("状態", "Status")}>
            <option value="open">{tr("未完了", "Open")}</option>
            <option value="closed">{tr("完了", "Closed")}</option>
            <option value="all">{tr("すべて", "All")}</option>
          </select>
          <label className="toggle small">
            <input type="checkbox" checked={mine} onChange={(e) => setMine(e.target.checked)} /> {tr("自分の担当", "Assigned to me")}
          </label>
          <input
            className="grow"
            type="search"
            value={query}
            placeholder={tr("検索", "Search")}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.nativeEvent.isComposing) setApplied(query.trim());
            }}
          />
          <Button size="sm" icon="refresh" onClick={list.reload} title={tr("再取得", "Refresh")} />
        </div>
        {source === "github" && !s.github.available && <div className="notice notice-amber small">{s.github.reason}</div>}
        {source === "backlog" && !s.backlog.space && <div className="notice notice-amber small">{tr("Backlogのスペースが未設定", "Backlog space is not set")}</div>}
        {source === "backlog" && !s.backlog.keyAvailable && (
          <div className="notice notice-amber small row row-wrap">
            <span className="grow">{tr("BacklogのAPIキーなし", "No Backlog API key")}</span>
            <Button size="sm" onClick={loadShellEnv} title={tr("ログインシェルの設定（~/.zshrc 等）から読み込みます。値は保存しません", "Loads it from your login shell settings (such as ~/.zshrc). The value isn't saved")}>
              {tr("読み込む", "Load")}
            </Button>
          </div>
        )}
        {keysText !== null && (
          <div className="row row-wrap small" style={{ marginTop: 6 }}>
            <input className="mono grow" value={keysText} placeholder="CC, WEB" onChange={(e) => setKeysText(e.target.value)} />
            <Button size="sm" variant="primary" onClick={saveKeys}>
              {tr("保存", "Save")}
            </Button>
          </div>
        )}
      </Card>
      <div className="issues-body">
        <div className="issues-list">
          <ErrorBox error={list.error} onRetry={list.reload} />
          {!list.data && !list.error && target && <Spinner />}
          {!target && <Empty title={source === "github" ? tr("リポジトリなし", "No repositories") : tr("プロジェクトキー未設定", "Project key not set")} />}
          {list.data && items.length === 0 && <Empty title={tr("課題なし", "No issues")} />}
          {items.map((i) => {
            const rel = related[i.key];
            return (
              <button key={i.key} className={`issue-row ${i.key === (pinned?.key ?? sel) ? "on" : ""}`} onClick={() => { setPinned(null); setSel(i.key); }}>
                <span className="mono dim nowrap">{i.key.replace(/^.*#/, "#")}</span>
                <span className="grow ellipsis" title={i.title}>
                  {i.title}
                </span>
                {i.draft && <Pill>draft</Pill>}
                {rel && <Pill tone="teal" title={[...rel.tasks.map((t: any) => tr(`タスク: ${t.title}`, `Task: ${t.title}`)), ...rel.units.map((u: any) => tr(`作業フォルダ: ${u.slug}`, `Working folder: ${u.slug}`))].join("\n")}>{tr("作業あり", "In progress")}</Pill>}
                {i.state && <Pill tone={/open|未対応|処理中/i.test(i.state) ? "info" : "muted"}>{i.state}</Pill>}
                <span className="dim small nowrap">{fmtRelative(i.updatedAt)}</span>
              </button>
            );
          })}
        </div>
        <div className="issues-detail">
          {selected ? (
            <IssueDetail
              projectId={projectId}
              item={selected}
              onAsk={() => useAssistant.getState().ask(issueAsk(selected, projectId))}
              onStart={() => openNewWork(projectId, issueNewWork(selected))}
            />
          ) : (
            null
          )}
        </div>
      </div>
    </div>
  );
}

function IssueDetail({ projectId, item, onAsk, onStart }: { projectId: string; item: any; onAsk: () => void; onStart: () => void }) {
  const navigate = useUi((s) => s.navigate);
  const d = useQuery<any>([], () => call("issue_get", { projectId, key: item.key }), [projectId, item.key]);
  const doc = d.data?.issue;
  const rel = d.data?.related ?? { tasks: [], units: [] };
  return (
    <Card>
      <div className="row row-wrap">
        <b className="grow">{item.title}</b>
        <Button size="sm" icon="globe" title={tr("ブラウザで開く", "Open in the browser")} onClick={() => notifyOnFail(call("open_external", { url: item.url }))} />
        <Button size="sm" onClick={onStart} title={tr("課題の題名とURLを入れて「新しい作業」を開きます", "Opens New work with the issue's title and URL filled in")}>
          {tr("新しい作業", "New work")}
        </Button>
        <Button size="sm" variant="primary" onClick={onAsk} title={tr("アシスタントの入力欄に依頼を入れます（送信はあなたが行います）。アシスタントが課題を読んで変更案を出します", "Puts a request in the assistant's input (you send it). The assistant reads the issue and drafts a proposal")}>
          {tr("アシスタント", "Assistant")}
        </Button>
      </div>
      <div className="row row-wrap small dim" style={{ margin: "4px 0 8px" }}>
        <span className="mono">{item.key}</span>
        {item.kind && <Pill>{item.kind}</Pill>}
        {item.state && <Pill>{item.state}</Pill>}
        {item.labels.map((l: string) => (
          <Pill key={l}>{l}</Pill>
        ))}
        {item.assignees.length > 0 && <span>{tr(<>担当: {item.assignees.join(", ")}</>, <>Assignee: {item.assignees.join(", ")}</>)}</span>}
        {item.due && <span>{tr(<>期限: {item.due}</>, <>Due: {item.due}</>)}</span>}
        {item.branch && <span>{tr(<>ブランチ: <span className="mono">{item.branch}</span></>, <>Branch: <span className="mono">{item.branch}</span></>)}</span>}
      </div>
      {(rel.tasks.length > 0 || rel.units.length > 0) && (
        <div className="notice small">
          <span className="dim">{tr("作業", "Work")} </span>
          {rel.tasks.map((t: any) => (
            <button key={t.id} className="linklike" onClick={() => navigate({ screen: "task", id: t.id })}>
              {t.title}
            </button>
          ))}
          {rel.units.map((u: any) => (
            <span key={u.id} className="mono"> {u.slug}</span>
          ))}
        </div>
      )}
      <ErrorBox error={d.error} onRetry={d.reload} />
      {!doc && !d.error && <Spinner />}
      {doc && (
        <div className="issue-doc">
          {doc.body ? <Markdown text={doc.body} /> : <div className="dim small">{tr("本文なし", "No description")}</div>}
          {doc.comments.length > 0 && <h3 className="small">{tr(<>コメント（{doc.comments.length}）</>, <>Comments ({doc.comments.length})</>)}</h3>}
          {doc.comments.map((c: any, i: number) => (
            <div key={i} className="issue-comment">
              <div className="dim small">
                {tr(<>{c.author ?? "不明"}・{fmtRelative(c.at)}</>, <>{c.author ?? "Unknown"} · {fmtRelative(c.at)}</>)}
              </div>
              <Markdown text={c.body} />
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}
