// 変更レビュー：比較基準を明示し、staged/unstaged/untracked/binary/巨大ファイルを区別して差分を表示する。
// テーマ・リポジトリ置き場のルートでは、リポジトリごとに分けて表示する（DEC-20261126-themes）。
// Git操作（DEC-20261127-git-in-app）：リポジトリごとの操作バー（GitBar）、ファイル・ハンク単位のステージ／解除／破棄。
import { useEffect, useState } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { useUi } from "../../../app/navigation/store";
import { useQuery } from "../../../shared/api/useQuery";
import { Branch, Button, ErrorBox, Icon, Loading, Pill, UnifiedDiff } from "../../../shared/ui";
import { fmtRelative } from "../../../shared/format";
import { OpenInMenu } from "../../workspace/PaneTools";
import { openFileInEditor, openFileView } from "../../workspace/actions";
import { viewKindOf } from "../../viewer/model";
import { useWorkspace, wsApply } from "../../workspace/store";
import { findPane, setChangeSelection, type ChangeSelection } from "../../workspace/layout";
import { TaskArchiveActions } from "../../tasks/TaskArchive";
import { ConfirmModal, GitBar, type Confirm } from "./GitBar";
import { plural, tr } from "../../../shared/i18n";
import { DiffComments } from "../../comments/DiffComments";
import { CommentDestBar, useCommentDest } from "../../comments/dest";
import { runBox } from "../../comments/store";

/** ファイル単位のGit操作（一覧の行のボタン） */
interface FileOps {
  stage: (paths: string[], repo?: string) => void;
  unstage: (paths: string[], repo?: string) => void;
  discard: (paths: string[], repo?: string) => void;
}

/** 複数リポジトリのとき、ファイルのパスは作業フォルダからの相対（<リポジトリ>/<パス>）で開く */
const joinRepo = (repo: string | undefined, path: string) => (repo ? `${repo}/${path}` : path);

/** そのセッションの作業フォルダが、変更を読んだ場所（rootDisplay。ホームは ~）と同じか。違えば相対パスでは伝わらない */
export function runsAt(cwd: string | null | undefined, rootDisplay: string | null | undefined): boolean {
  return !!cwd && !!rootDisplay && (cwd === rootDisplay || cwd.replace(/^\/Users\/[^/]+/, "~") === rootDisplay);
}

/** onPick：ファイルを押したときに、ここで差分を出さずに渡す（右パネル。「変更」ペインで見せる。DEC-20261205-right-panel-and-changes-pane） */
export function ChangesPanel({ workspaceId, paneId, onPick }: { workspaceId: string; paneId?: string; onPick?: (selection: ChangeSelection) => void }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery([], () => call<any>("git_changes", { workspaceId }), [workspaceId]);
  // セッションの差分なら、そのタスクのステータスをこの画面から人の判断で進められるようにする
  const runId = workspaceId.startsWith("run:") ? workspaceId.slice(4) : null;
  const run = useQuery(["runs"], () => (runId ? call<any[]>("session_list", { filter: { runIds: [runId] } }) : Promise.resolve([])), [runId]);
  const taskId: string | undefined = run.data?.[0]?.taskId;
  // 変更ファイルをyokeのエディタ（nvim/vim、DEC-20261127-editor-pane）で開く。外部=trueなら既定の外部エディタ（Cursor等）
  // パスはリポジトリ直下からの相対。実パスはyoke側で解決・検証する
  const openFile = (path: string, repo: string | undefined, external: boolean) =>
    external
      ? call("open_in_app", { target: workspaceId, app: null, kind: "editor", path: joinRepo(repo, path) }).catch((e) => toast("error", errorMessage(e)))
      : openFileInEditor(workspaceId, joinRepo(repo, path));
  const viewFile = (path: string, repo: string | undefined) => openFileView(workspaceId, joinRepo(repo, path));
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  /** ファイル・ハンクのGit操作。終わったら一覧（と選択中の差分）を読み直す */
  const gitOp = async (op: string, args: Record<string, unknown>, repo?: string) => {
    try {
      const r = await call<any>("git_op", { workspaceId, repo: repo ?? null, op, args });
      for (const t of r.trashed ?? []) toast("info", tr(`${t.path} をゴミ箱へ移しました`, `Moved ${t.path} to the Trash`));
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      q.reload();
    }
  };
  const ops: FileOps = {
    stage: (paths, repo) => void gitOp("stage", { paths }, repo),
    unstage: (paths, repo) => void gitOp("unstage", { paths }, repo),
    discard: (paths, repo) =>
      setConfirm({
        title: paths.length > 1 ? tr(`${paths.length} ファイルの変更を破棄しますか？`, `Discard changes in ${plural(paths.length, "file")}?`) : tr("変更を破棄しますか？", "Discard changes?"),
        message: tr(`${paths.slice(0, 10).join("\n")}${paths.length > 10 ? "\n…" : ""}\n\n作業ツリーの変更を戻します（ステージした内容は残ります）。未追跡のファイルはゴミ箱へ移します。`, `${paths.slice(0, 10).join("\n")}${paths.length > 10 ? "\n…" : ""}\n\nReverts changes in the working tree (staged changes are kept). Untracked files are moved to the Trash.`),
        label: tr("破棄", "Discard"),
        danger: true,
        run: () => void gitOp("discard", { paths }, repo),
      }),
  };
  const [localSel, setLocalSel] = useState<ChangeSelection | null>(null);
  const savedSel = useWorkspace((s) => {
    if (!paneId) return null;
    const v = findPane(s.ws, paneId)?.pane.view;
    return v?.type === "changes" ? v.selection ?? null : null;
  });
  const sel = paneId ? savedSel : localSel;
  const setSel = (selection: ChangeSelection | null) => {
    if (paneId) return wsApply((ws) => setChangeSelection(ws, paneId, selection));
    setLocalSel(selection);
    if (selection) onPick?.(selection);
  };
  // 同じ差分の再取得中は前回の結果を残す。対象が変わったら、古い差分とハンクの操作を隠す。
  const diffKey = sel ? JSON.stringify([workspaceId, sel.repo ?? null, sel.path, sel.kind]) : null;
  const diffQuery = useQuery([], async () => {
    if (!sel || onPick || diffKey === null) return null;
    try {
      const data = await call<any>("git_diff", { workspaceId, path: sel.path, kind: sel.kind, repo: sel.repo ?? null });
      return { key: diffKey, data, error: null };
    } catch (error) {
      return { key: diffKey, data: null, error };
    }
  }, [diffKey, Boolean(onPick), q.data?.checkedAt]);
  const currentDiff = diffQuery.data?.key === diffKey ? diffQuery.data : null;
  const diff = currentDiff?.data ?? null;
  const diffErr = currentDiff?.error ?? null;
  // 差分の行へのコメントの送り先（DEC-20261223-diff-line-comments）
  const selPath = sel ? joinRepo(sel.repo, sel.path) : "";
  const fullPath = q.data?.rootDisplay ? `${q.data.rootDisplay}/${selPath}` : selPath;
  const dest = useCommentDest({ target: workspaceId, kind: "diff", key: `diff:${workspaceId}:${selPath}:${sel?.kind ?? ""}`, here: runsAt(run.data?.[0]?.cwd, q.data?.rootDisplay) ? selPath : fullPath, elsewhere: fullPath, enabled: !!sel && !onPick });
  // 一定間隔で再取得（ファイル監視の代わり）
  useEffect(() => {
    const t = setInterval(() => q.reload(), 8000);
    return () => clearInterval(t);
  }, [q.reload]); // eslint-disable-line react-hooks/exhaustive-deps
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Loading />;
  const d = q.data;
  const head = (
    <>
      {taskId && <TaskArchiveActions taskId={taskId} unitId={run.data?.[0]?.unitId ?? null} />}
      {confirm && <ConfirmModal c={confirm} onClose={() => setConfirm(null)} />}
    </>
  );
  // ハンク単位の操作（未ステージ：ステージ・破棄／ステージ済み：解除）と、その位置をエディタで開く
  const hunks: any[] = diff?.hunks ?? [];
  const hunkTools =
    sel && diff && (sel.kind === "staged" || sel.kind === "unstaged") && hunks.length > 0
      ? (i: number) => {
          const h = hunks[i];
          if (!h) return null;
          const args = { path: sel.path, hunkId: h.id };
          return (
            <>
              {sel.kind === "unstaged" ? (
                <>
                  <button className="hunk-btn" title={tr("この部分だけステージ", "Stage this hunk only")} aria-label={tr("この部分だけステージ", "Stage this hunk only")} onClick={() => void gitOp("stage_hunk", args, sel.repo)}>
                    +
                  </button>
                  <button
                    className="hunk-btn hunk-btn-danger"
                    title={tr("この部分の変更を作業ツリーから戻す", "Revert this hunk in the working tree")}
                    aria-label={tr("この部分の変更を破棄", "Discard this hunk")}
                    onClick={() => setConfirm({ title: tr("この部分の変更を破棄しますか？", "Discard this hunk?"), message: tr(`${sel.path}（${h.newStart}行目付近）の変更を作業ツリーから戻します。`, `Reverts the change in ${sel.path} (around line ${h.newStart}) in the working tree.`), label: tr("破棄", "Discard"), danger: true, run: () => void gitOp("discard_hunk", args, sel.repo) })}
                  >
                    ↺
                  </button>
                </>
              ) : (
                <button className="hunk-btn" title={tr("この部分だけステージを解除", "Unstage this hunk only")} aria-label={tr("この部分だけステージを解除", "Unstage this hunk only")} onClick={() => void gitOp("unstage_hunk", args, sel.repo)}>
                  −
                </button>
              )}
              <button className="hunk-btn" title={tr("この位置をエディタで開く", "Open this location in the editor")} onClick={() => void openFileInEditor(workspaceId, joinRepo(sel.repo, sel.path), h.newStart)}>
                ✎
              </button>
            </>
          );
        }
      : undefined;
  const selected = sel && !onPick && (
    <div>
      <div className="row small" style={{ margin: "6px 0" }}>
        <b className="mono ellipsis grow" title={joinRepo(sel.repo, sel.path)}>{joinRepo(sel.repo, sel.path)}</b>
        <CommentDestBar dest={dest} />
        <OpenInMenu target={workspaceId} path={joinRepo(sel.repo, sel.path)} compact />
        <Pill>{({ staged: tr("ステージ済み", "Staged"), unstaged: tr("未ステージ", "Unstaged"), untracked: tr("未追跡", "Untracked"), base: tr("基準から", "Since base") } as any)[sel.kind]}</Pill>
      </div>
      <ErrorBox error={diffErr} />
      {diff?.hunkNote && <div className="dim small">{diff.hunkNote}</div>}
      {diff ? (
        <DiffComments box={dest.runId ? runBox(dest.runId) : null} source={dest.source} version={diff.diff.text}>
          <UnifiedDiff text={diff.diff.text} truncated={diff.diff.truncated} binary={diff.diff.binary} tooLarge={diff.diff.tooLarge} hunkTools={hunkTools} lineNumbers />
        </DiffComments>
      ) : (
        !diffErr && <Loading />
      )}
    </div>
  );

  // 選んだファイルはペインの先頭ですぐ読む。一覧とGitの操作は右パネルにあるので重ねない。
  if (paneId && selected) {
    return (
      <div>
        {confirm && <ConfirmModal c={confirm} onClose={() => setConfirm(null)} />}
        <div className="row small" style={{ marginBottom: 6 }}>
          <Button size="sm" onClick={() => setSel(null)}>{tr("一覧に戻る", "Back to list")}</Button>
          <div className="spacer" />
          <Button size="sm" icon="refresh" onClick={q.reload} title={tr(`更新（${fmtRelative(d.checkedAt)}）`, `Refresh (${fmtRelative(d.checkedAt)})`)} />
        </div>
        {selected}
      </div>
    );
  }

  if (d.multi) {
    const repos: any[] = d.repos ?? [];
    const changed = repos.filter((r) => r.error || r.files.length > 0 || (r.committedSinceBase ?? []).length > 0);
    const quiet = repos.filter((r) => !changed.includes(r));
    const total = changed.reduce((n, r) => n + r.files.length, 0);
    const incomplete = repos.some((r) => r.error);
    const count = incomplete
      ? total > 0
        ? tr(`未コミット ${total} ファイル（一部未取得）`, `${plural(total, "uncommitted file")} (some unavailable)`)
        : tr("未コミットの変更を確認できません", "Couldn't check uncommitted changes")
      : total > 0
        ? tr(`未コミット ${total} ファイル`, `${plural(total, "uncommitted file")}`)
        : tr("未コミットの変更なし", "No uncommitted changes");
    const existing = repos.some((r) => r.base?.existingCwd);
    const baseText = existing ? tr("各リポジトリのHEAD（起動前の未コミット変更を含む）", "HEAD of each repository (includes changes uncommitted before launch)") : tr("作業フォルダの作成時のコミット", "The commit when the working folder was created");
    return (
      <div>
        {head}
        {/* 比較基準はツールチップで出す（DEC-20261130-wording-and-visuals） */}
        <div className="row small" style={{ marginBottom: 6 }}>
          <span className="muted ellipsis grow" title={tr(`比較基準: ${baseText}\n${d.rootDisplay} の ${repos.length} リポジトリ\n確認 ${fmtRelative(d.checkedAt)}`, `Compared with: ${baseText}\n${plural(repos.length, "repository", "repositories")} in ${d.rootDisplay}\nChecked ${fmtRelative(d.checkedAt)}`)}>
            {count}
          </span>
          <Button size="sm" icon="refresh" onClick={q.reload} title={tr(`更新（${fmtRelative(d.checkedAt)}）`, `Refresh (${fmtRelative(d.checkedAt)})`)} />
        </div>
        {changed.map((r) => (
          <div key={r.repo} className="repo-changes">
            <div className="repo-changes-head small" title={r.base?.label}>
              <Icon name="folder" size={13} />
              <b className="mono ellipsis">{r.repo}</b>
              <span className="dim ellipsis">
                <Branch>{r.branch ?? "detached"}</Branch>
              </span>
              <div className="spacer" />
              <span className="dim" title={tr("未コミットのファイル数", "Uncommitted file count")}>{r.files.length}</span>
            </div>
            {!r.error && <GitBar workspaceId={workspaceId} repo={r.repo} onChanged={q.reload} refreshKey={d.checkedAt} />}
            {r.error ? <div className="notice notice-amber small">{r.error}</div> : <FileList d={r} repo={r.repo} sel={sel} setSel={setSel} openFile={openFile} viewFile={viewFile} ops={ops} />}
          </div>
        ))}
        {quiet.length > 0 && (
          <details className="dim small repo-changes-quiet">
            <summary title={quiet.map((r) => tr(`${r.repo}（${r.branch ?? "detached"}）`, `${r.repo} (${r.branch ?? "detached"})`)).join("\n")}>
              {tr(<>変更なし {quiet.length}</>, <>No changes {quiet.length}</>)}
            </summary>
            {quiet.map((r) => (
              <div key={r.repo} className="repo-changes">
                <div className="repo-changes-head small">
                  <Icon name="folder" size={13} />
                  <b className="mono ellipsis">{r.repo}</b>
                </div>
                <GitBar workspaceId={workspaceId} repo={r.repo} onChanged={q.reload} showCommit={false} refreshKey={d.checkedAt} />
              </div>
            ))}
          </details>
        )}
        {selected}
      </div>
    );
  }

  const files: any[] = d.files ?? [];
  return (
    <div>
      {head}
      <div className="row small" style={{ marginBottom: 6 }}>
        <span className="muted ellipsis grow" title={tr(`比較基準: ${d.base.label}${d.base.existingCwd ? "\n起動前からある変更も含みます" : ""}`, `Compared with: ${d.base.label}${d.base.existingCwd ? "\nIncludes changes from before launch" : ""}`)}>
          {files.length > 0 ? tr(`未コミット ${files.length} ファイル`, `${plural(files.length, "uncommitted file")}`) : tr("未コミットの変更なし", "No uncommitted changes")}
        </span>
        <Button size="sm" icon="refresh" onClick={q.reload} title={tr(`更新（${fmtRelative(d.checkedAt)}）`, `Refresh (${fmtRelative(d.checkedAt)})`)} />
      </div>
      <GitBar workspaceId={workspaceId} onChanged={q.reload} refreshKey={d.checkedAt} />
      <FileList d={d} sel={sel} setSel={setSel} openFile={openFile} viewFile={viewFile} ops={ops} />
      {selected}
    </div>
  );
}

/** 1つのリポジトリの変更一覧（作業ツリーの変更と、基準以降にコミット済みの変更）。 */
function FileList({ d, repo, sel, setSel, openFile, viewFile, ops }: { d: any; repo?: string; sel: ChangeSelection | null; setSel: (s: ChangeSelection) => void; openFile: (path: string, repo: string | undefined, external: boolean) => void; viewFile: (path: string, repo: string | undefined) => void; ops: FileOps }) {
  const files: any[] = d.files ?? [];
  const isSel = (path: string, kind?: string) => sel?.path === path && (sel?.repo ?? undefined) === repo && (!kind || sel?.kind === kind);
  const unstagedPaths = files.filter((f) => f.untracked || f.unstaged !== ".").map((f) => f.path);
  const stagedPaths = files.filter((f) => !f.untracked && f.staged !== ".").map((f) => f.path);
  return (
    <>
      {files.length > 0 && (
        <div className="row small filelist-actions">
          <span className="dim grow">
            {tr(<>ステージ {stagedPaths.length}/{files.length}</>, <>Staged {stagedPaths.length}/{files.length}</>)}
          </span>
          {unstagedPaths.length > 0 && (
            <button className="hunk-btn" onClick={() => ops.stage(unstagedPaths, repo)} title={tr("未ステージ・未追跡をすべてステージ", "Stage all unstaged and untracked files")} aria-label={tr("すべてステージ", "Stage all")}>
              +
            </button>
          )}
          {stagedPaths.length > 0 && (
            <button className="hunk-btn" onClick={() => ops.unstage(stagedPaths, repo)} title={tr("ステージをすべて解除（変更は残ります）", "Unstage all (changes are kept)")} aria-label={tr("ステージをすべて解除", "Unstage all")}>
              −
            </button>
          )}
        </div>
      )}
      <div className="filelist">
        {files.map((f) => {
          const kinds: { kind: ChangeSelection["kind"]; tag: string; cls: string; title: string }[] = [];
          if (f.untracked) kinds.push({ kind: "untracked", tag: "?", cls: "file-tag-u", title: tr("未追跡", "Untracked") });
          else {
            if (f.staged !== ".") kinds.push({ kind: "staged", tag: f.staged, cls: "file-tag-s", title: tr("ステージ済み", "Staged") });
            if (f.unstaged !== ".") kinds.push({ kind: "unstaged", tag: f.unstaged, cls: "", title: tr("未ステージ", "Unstaged") });
          }
          const pick = (kind: ChangeSelection["kind"]) => setSel(repo ? { path: f.path, kind, repo } : { path: f.path, kind });
          return (
            <div key={f.path} className={`file ${isSel(f.path) && sel?.kind !== "base" ? "on" : ""}`} onClick={() => pick(kinds[kinds.length - 1]?.kind ?? "unstaged")}>
              <span className="grow ellipsis mono" title={f.origPath ? `${f.origPath} → ${f.path}` : f.path}>
                {f.path}
              </span>
              {f.binary && <Pill>binary</Pill>}
              {f.large && <Pill>{tr("大きい", "Large")}</Pill>}
              {f.conflicted && <Pill tone="red">{tr("競合", "Conflict")}</Pill>}
              {(f.untracked || f.unstaged !== ".") && (
                <button
                  className="iconbtn file-act"
                  title={f.conflicted ? tr("解消したらステージ（競合を解消済みにする）", "Stage once resolved (marks the conflict as resolved)") : tr("ステージ", "Stage")}
                  aria-label={tr(`${f.path} をステージ`, `Stage ${f.path}`)}
                  onClick={(e) => {
                    e.stopPropagation();
                    ops.stage([f.path], repo);
                  }}
                >
                  +
                </button>
              )}
              {!f.untracked && f.staged !== "." && !f.conflicted && (
                <button
                  className="iconbtn file-act"
                  title={tr("ステージを解除（変更は残ります）", "Unstage (changes are kept)")}
                  aria-label={tr(`${f.path} のステージを解除`, `Unstage ${f.path}`)}
                  onClick={(e) => {
                    e.stopPropagation();
                    ops.unstage([f.path], repo);
                  }}
                >
                  −
                </button>
              )}
              {(f.untracked || f.unstaged !== ".") && !f.conflicted && (
                <button
                  className="iconbtn file-act"
                  title={f.untracked ? tr("ゴミ箱へ移す", "Move to Trash") : tr("作業ツリーの変更を破棄", "Discard working tree changes")}
                  aria-label={tr(`${f.path} の変更を破棄`, `Discard changes in ${f.path}`)}
                  onClick={(e) => {
                    e.stopPropagation();
                    ops.discard([f.path], repo);
                  }}
                >
                  ↺
                </button>
              )}
              {f.staged !== "D" && f.unstaged !== "D" && viewKindOf(f.path) && (
                <button
                  className="iconbtn file-open"
                  title={tr("読みやすく表示する", "Show in a readable view")}
                  aria-label={tr(`${f.path} を表示する`, `View ${f.path}`)}
                  onClick={(e) => {
                    e.stopPropagation();
                    viewFile(f.path, repo);
                  }}
                >
                  <Icon name="eye" size={12} />
                </button>
              )}
              {f.staged !== "D" && f.unstaged !== "D" && (
                <button
                  className="iconbtn file-open"
                  title={tr("エディタで開く（⌥クリックで外部のエディタ）", "Open in the editor (⌥-click for an external editor)")}
                  aria-label={tr(`${f.path} をエディタで開く`, `Open ${f.path} in the editor`)}
                  onClick={(e) => {
                    e.stopPropagation();
                    openFile(f.path, repo, e.altKey);
                  }}
                >
                  <Icon name="code" size={12} />
                </button>
              )}
              {kinds.map((k) => (
                <span
                  key={k.kind}
                  className={`file-tag ${k.cls}`}
                  title={k.title}
                  onClick={(e) => {
                    e.stopPropagation();
                    pick(k.kind);
                  }}
                >
                  {k.tag}
                </span>
              ))}
            </div>
          );
        })}
      </div>
      {(d.committedSinceBase ?? []).length > 0 && (
        <details className="committed-changes">
          <summary className="dim small" title={d.base?.label}>
            {tr(`コミット済み ${d.committedSinceBase.length} ファイル`, `${plural(d.committedSinceBase.length, "committed file")}`)}
          </summary>
          <div className="dim small" style={{ margin: "6px 0" }}>
            {tr(`比較基準: ${d.base?.label ?? "HEAD"}`, `Compared with: ${d.base?.label ?? "HEAD"}`)}
          </div>
          <div className="filelist">
            {d.committedSinceBase.map((f: any) => (
              <div key={f.path} className={`file ${isSel(f.path, "base") ? "on" : ""}`} onClick={() => setSel(repo ? { path: f.path, kind: "base", repo } : { path: f.path, kind: "base" })}>
                <Icon name="check" size={14} />
                <span className="grow ellipsis mono">{f.path}</span>
                {f.binary && <Pill>binary</Pill>}
              </div>
            ))}
          </div>
        </details>
      )}
    </>
  );
}
