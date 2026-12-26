// Git操作（DEC-20261127-git-in-app）：変更レビューの上に置く、リポジトリごとの操作バー。
// ブランチの切替・作成、取得・pull・push、コミット、stash、merge・rebase（途中の続ける／中止）、履歴。
// 実行はyoke側の限定コマンド（git_op）。出力は信頼しない表示データとして文字列のまま出す。
import { labels, tr } from "../../../shared/i18n";
import { useEffect, useMemo, useRef, useState } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { useUi } from "../../../app/navigation/store";
import { useQuery } from "../../../shared/api/useQuery";
import { Button, ErrorBox, Hint, Icon, Modal, Pill, Spinner } from "../../../shared/ui";
import { fmtRelative } from "../../../shared/format";
import { PaneMenu, type PaneMenuItem } from "../../workspace/PaneTools";
import { ConfirmModal, type Confirm } from "../approvals/ConfirmModal";
import { MainTestNotice, endConfirm, mainTestOp, startConfirm } from "./mainTest";

export { ConfirmModal, type Confirm };
import { branchChoices, commitBlocker, isProtectedBranch, operationNotice, outputSummary, syncLabel, type RepoState } from "./gitView";


const OP_LABEL: Record<string, string> = labels(() => ({
  fetch: tr("取得", "Fetch"),
  pull: "pull",
  push: "push",
  commit: tr("コミット", "Commit"),
  switch: tr("ブランチの切替", "Switch branch"),
  create_branch: tr("ブランチの作成", "Create branch"),
  stash_push: "stash",
  stash_pop: tr("stashを戻す", "Pop stash"),
  stash_apply: tr("stashの適用", "Apply stash"),
  stash_drop: tr("stashの削除", "Drop stash"),
  merge: "merge",
  rebase: "rebase",
  abort: tr("中止", "Abort"),
  continue: tr("続ける", "Continue"),
}));

/** refreshKey：変更一覧を読み直した時刻（エージェントのコミット等で変わるupstreamとの差を追う） */
export function GitBar({ workspaceId, repo, onChanged, showCommit = true, refreshKey }: { workspaceId: string; repo?: string; onChanged: () => void; showCommit?: boolean; refreshKey?: string }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery<RepoState & Record<string, any>>(["git"], () => call("git_repo_state", { workspaceId, repo: repo ?? null }), [workspaceId, repo, refreshKey]);
  const [running, setRunning] = useState<string | null>(null);
  const [err, setErr] = useState<unknown>(null);
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const [branchOpen, setBranchOpen] = useState(false);
  const [refOp, setRefOp] = useState<"merge" | "rebase" | null>(null);
  const [showLog, setShowLog] = useState(false);
  // コミット欄はステージしたものがあるとき（または直前のコミットを修正するとき）だけ出す
  const [amendOpen, setAmendOpen] = useState(false);
  const s = q.data;
  // 本線で試す（DEC-20261203-try-on-main-clone）：作業フォルダの状態を本線のクローンへ持ち込み中か。bare などで使えなければ null
  const mt = useQuery<any>(["git", "mainTests"], () => call("main_test_status", { workspaceId, repo: repo ?? null }).catch(() => null), [workspaceId, repo, refreshKey]);
  const [mtBusy, setMtBusy] = useState(false);
  const mainTest = async (op: "start" | "end", forget = false) => {
    setMtBusy(true);
    setErr(null);
    try {
      await mainTestOp(op, workspaceId, repo ?? null, forget);
    } catch (e) {
      setErr(e);
    } finally {
      setMtBusy(false);
      mt.reload();
      q.reload();
      onChanged();
    }
  };

  /** git_op を実行する。成功したら出力の要約を出し、一覧と状態を読み直す */
  const run = async (op: string, args: Record<string, unknown> = {}): Promise<boolean> => {
    setRunning(op);
    setErr(null);
    try {
      const r = await call<any>("git_op", { workspaceId, repo: repo ?? null, op, args });
      const sum = outputSummary(r.output);
      toast("success", tr(`${OP_LABEL[op] ?? op}：完了${sum ? `（${sum}）` : ""}`, `${OP_LABEL[op] ?? op}: done${sum ? ` (${sum})` : ""}`));
      for (const t of r.trashed ?? []) toast("info", tr(`${t.path} をゴミ箱へ移しました`, `Moved ${t.path} to the Trash`));
      return true;
    } catch (e) {
      setErr(e);
      return false;
    } finally {
      setRunning(null);
      q.reload();
      onChanged();
    }
  };

  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!s) return null;
  const notice = operationNotice(s);
  const push = (force = false) => {
    const go = () => void run("push", { force });
    if (force) setConfirm({ title: tr("強制pushしますか？", "Force push?"), message: tr(`${s.branch} を --force-with-lease でpushします。リモートで他の人が追加したコミットがあれば止まります。`, `Pushes ${s.branch} with --force-with-lease. It stops if someone else has added commits on the remote.`), label: tr("強制push", "Force push"), danger: true, run: go });
    else if (isProtectedBranch(s.branch)) setConfirm({ title: tr(`${s.branch} へ直接pushしますか？`, `Push directly to ${s.branch}?`), message: tr(`既定のブランチ ${s.branch} へpushします。`, `Pushes to the default branch ${s.branch}.`), label: "push", run: go });
    else go();
  };
  const m = mt.data;
  const startMainTest = () => {
    if (!m) return;
    if (!m.canStart) {
      setErr(new Error((m.startBlockers ?? []).join("\n")));
      return;
    }
    setConfirm(startConfirm(m, () => void mainTest("start")));
  };
  const more: (PaneMenuItem | "sep")[] = [
    ...(m && !m.isMain && !m.active ? [{ label: tr("本線で試す", "Test in main"), icon: "play", title: tr("この作業フォルダの今の状態を本線のクローンへ持ち込む（docker などのテスト用）", "Bring this working folder's current state into the main clone (for tests such as docker)"), onClick: startMainTest }, "sep" as const] : []),
    { label: tr("pull（rebase）", "pull (rebase)"), icon: "refresh", onClick: () => void run("pull", { mode: "rebase" }) },
    { label: tr("強制push", "Force push"), icon: "alert", danger: true, title: "--force-with-lease", onClick: () => push(true) },
    "sep",
    { label: "stash", icon: "history", onClick: () => void run("stash_push", { untracked: true }) },
    { label: "merge", icon: "branch", onClick: () => setRefOp("merge") },
    { label: "rebase", icon: "branch", onClick: () => setRefOp("rebase") },
    "sep",
    { label: showLog ? tr("履歴を隠す", "Hide history") : tr("履歴を表示", "Show history"), icon: "file", onClick: () => setShowLog(!showLog) },
    ...(showCommit ? [{ label: "amend", icon: "history", onClick: () => setAmendOpen(true) }] : []),
  ];
  const busy = !!running || mtBusy;
  return (
    <div className="gitbar">
      <div className="gitbar-row small">
        <button className="gitbar-branch" title={`${syncLabel(s)}${s.upstream ? `\nupstream: ${s.upstream}` : ""}`} onClick={() => setBranchOpen(true)} disabled={busy}>
          <Icon name="branch" size={13} />
          <b className="mono ellipsis">{s.branch ?? "detached"}</b>
          <Icon name="chevron" size={11} />
        </button>
        <div className="spacer" style={{ minWidth: 0 }} />
        <Button size="sm" onClick={async () => { await run("fetch"); }} disabled={busy || !s.hasOrigin} title={`fetch${s.lastFetch ? tr(`\n最後の取得 ${fmtRelative(s.lastFetch)}`, `\nLast fetched ${fmtRelative(s.lastFetch)}`) : tr("\norigin から取得（fetch --prune）", "\nFetch from origin (fetch --prune)")}`} icon="fetch" />
        <Button size="sm" onClick={async () => { await run("pull", { mode: "ff" }); }} disabled={busy || !s.upstream} title={tr("pull\nfast-forwardだけ（pull --ff-only）。分岐していれば止まります", "pull\nFast-forward only (pull --ff-only). Stops if the branches have diverged")} icon={s.behind ? undefined : "pull"}>
          {s.behind ? (
            <span className="btn-icon-count">
              <Icon name="pull" size={14} />
              {s.behind}
            </span>
          ) : undefined}
        </Button>
        <Button size="sm" variant={s.ahead ? "primary" : "secondary"} onClick={() => push()} disabled={busy || !s.branch || !s.hasOrigin} title={s.upstream ? tr(`push\n${s.upstream} へpush`, `push\nPush to ${s.upstream}`) : tr("push\norigin に同じ名前でpushし、upstreamにします", "push\nPushes to origin with the same name and sets it as upstream")} icon={s.ahead ? undefined : "push"}>
          {s.ahead ? (
            <span className="btn-icon-count">
              <Icon name="push" size={14} />
              {s.ahead}
            </span>
          ) : undefined}
        </Button>
        <PaneMenu items={more} label={tr("Gitのほかの操作", "More Git actions")} />
      </div>
      {s.agents.length > 0 && (
        <div className="small">
          <Pill tone="amber" title={tr(`同時に操作すると衝突することがあります\n${s.agents.join("\n")}`, `Working at the same time may cause conflicts\n${s.agents.join("\n")}`)}>
            {tr(<>エージェント稼働中 {s.agents.length}</>, <>Agents running {s.agents.length}</>)}
          </Pill>
        </div>
      )}
      {m?.active && <MainTestNotice m={m} busy={busy} onStart={startMainTest} onEnd={(forget) => (forget ? void mainTest("end", true) : setConfirm(endConfirm(m, () => void mainTest("end"))))} />}
      {notice && (
        <div className="notice notice-amber small row row-wrap">
          <span className="grow">{notice}</span>
          <Button size="sm" variant="primary" disabled={busy || s.conflicted > 0} onClick={async () => { await run("continue"); }}>
            {tr("続ける", "Continue")}
          </Button>
          <Button size="sm" variant="danger" disabled={busy} onClick={() => setConfirm({ title: tr(`${s.operation} を中止しますか？`, `Abort ${s.operation}?`), message: tr("始める前の状態に戻します。解消した競合の内容も失われます。", "Returns to the state before it started. Resolved conflicts are lost too."), label: tr("中止", "Abort"), danger: true, run: () => void run("abort") })}>
            {tr("中止", "Abort")}
          </Button>
        </div>
      )}
      {running && (
        <div className="small gitbar-running">
          <Spinner /> {tr(<>{OP_LABEL[running] ?? running} を実行中…</>, <>Running: {OP_LABEL[running] ?? running}…</>)}
        </div>
      )}
      {!!err && <pre className="gitbar-error small">{errorMessage(err)}</pre>}
      {showCommit && (s.staged > 0 || amendOpen) && (
        <CommitBox
          key={`${workspaceId}|${repo ?? ""}|${amendOpen}`}
          state={s}
          busy={busy}
          initialAmend={amendOpen}
          onCancelAmend={() => setAmendOpen(false)}
          onCommit={async (message, amend) => {
            const ok = await run("commit", { message, amend });
            if (ok) setAmendOpen(false);
            return ok;
          }}
        />
      )}
      {s.stashes.length > 0 && (
        <details className="gitbar-stash small">
          <summary>stash {s.stashes.length}</summary>
          {s.stashes.map((st) => (
            <div key={st.index} className="row gitbar-stash-row">
              <span className="mono dim">{st.index}</span>
              <span className="grow ellipsis" title={st.message}>
                {st.message}
              </span>
              <Button size="sm" disabled={busy} onClick={async () => { await run("stash_pop", { index: st.index }); }} title={tr("作業ツリーへ戻してstashから消す", "Apply to the working tree and remove from the stash")}>
                {tr("戻す", "Pop")}
              </Button>
              <Button size="sm" disabled={busy} onClick={async () => { await run("stash_apply", { index: st.index }); }} title={tr("作業ツリーへ戻す（stashは残す）", "Apply to the working tree (keeps the stash)")}>
                {tr("適用", "Apply")}
              </Button>
              <Button size="sm" variant="danger" disabled={busy} onClick={() => setConfirm({ title: tr("stashを削除しますか？", "Drop this stash?"), message: st.message, label: tr("削除", "Drop"), danger: true, run: () => void run("stash_drop", { index: st.index }) })}>
                {tr("削除", "Drop")}
              </Button>
            </div>
          ))}
        </details>
      )}
      {showLog && <GitLog workspaceId={workspaceId} repo={repo} />}
      {branchOpen && (
        <BranchDialog
          workspaceId={workspaceId}
          repo={repo}
          onClose={() => setBranchOpen(false)}
          onRun={async (op, args) => {
            const ok = await run(op, args);
            if (ok) setBranchOpen(false);
          }}
        />
      )}
      {refOp && (
        <RefDialog
          op={refOp}
          workspaceId={workspaceId}
          repo={repo}
          current={s.branch}
          onClose={() => setRefOp(null)}
          onRun={async (ref) => {
            setRefOp(null);
            await run(refOp, { ref });
          }}
        />
      )}
      {confirm && <ConfirmModal c={confirm} onClose={() => setConfirm(null)} />}
    </div>
  );
}



function CommitBox({ state, busy, onCommit, initialAmend, onCancelAmend }: { state: RepoState; busy: boolean; onCommit: (message: string, amend: boolean) => Promise<boolean>; initialAmend: boolean; onCancelAmend: () => void }) {
  const [msg, setMsg] = useState("");
  const [amend, setAmend] = useState(initialAmend);
  const why = commitBlocker(msg, state.staged, amend, state.conflicted);
  const submit = async () => {
    if (why || busy) return;
    if (await onCommit(msg, amend)) {
      setMsg("");
      setAmend(false);
    }
  };
  return (
    <div className="gitbar-commit">
      <textarea
        rows={msg.includes("\n") ? 4 : 1}
        value={msg}
        placeholder={amend ? tr("直前のメッセージ", "Previous message") : tr("コミットメッセージ", "Commit message")}
        aria-label={tr("コミットメッセージ", "Commit message")}
        spellCheck={false}
        onChange={(e) => setMsg(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && e.metaKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            void submit();
          }
        }}
      />
      <div className="row small">
        <label className="toggle small nowrap" title={tr("直前のコミットを作り直す（pushしたコミットに使うと強制pushが必要になります）", "Rewrites the last commit (if it was pushed, you'll need to force push)")}>
          <input
            type="checkbox"
            checked={amend}
            onChange={(e) => {
              setAmend(e.target.checked);
              if (!e.target.checked) onCancelAmend();
            }}
          />{" "}
          amend
        </label>
        <div className="spacer" />
        <Button size="sm" variant="primary" disabled={!!why || busy} onClick={submit} title={why ?? "⌘Enter"}>
          {amend ? "amend" : tr(`コミット ${state.staged}`, `Commit ${state.staged}`)}
        </Button>
      </div>
    </div>
  );
}

function GitLog({ workspaceId, repo }: { workspaceId: string; repo?: string }) {
  const q = useQuery<any>(["git"], () => call("git_log", { workspaceId, repo: repo ?? null, limit: 50 }), [workspaceId, repo]);
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Spinner />;
  const commits: any[] = q.data.commits ?? [];
  if (commits.length === 0) return <div className="dim small">{tr("コミットなし", "No commits")}</div>;
  return (
    <div className="gitlog small">
      {commits.map((c) => (
        <div key={c.hash} className="gitlog-row" title={`${c.hash}\n${c.author}\n${c.date}`}>
          <span className={`mono ${c.unpushed ? "amber" : "dim"}`} title={c.unpushed ? tr("まだpushしていません", "Not pushed yet") : undefined}>
            {c.unpushed ? "↑" : " "}
            {c.short}
          </span>
          <span className="grow ellipsis">{c.subject}</span>
          {c.refs
            .slice(0, 2)
            .map((r: string) => (
              <Pill key={r} tone={r.startsWith("HEAD") ? "teal" : "muted"}>
                {r.replace(/^HEAD -> /, "")}
              </Pill>
            ))}
          <span className="dim nowrap">{fmtRelative(c.date)}</span>
        </div>
      ))}
    </div>
  );
}

function BranchDialog({ workspaceId, repo, onClose, onRun }: { workspaceId: string; repo?: string; onClose: () => void; onRun: (op: string, args: Record<string, unknown>) => Promise<void> }) {
  const q = useQuery<any>([], () => call("git_branches", { workspaceId, repo: repo ?? null }), [workspaceId, repo]);
  const [filter, setFilter] = useState("");
  const [newName, setNewName] = useState("");
  const [start, setStart] = useState("");
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);
  const d = q.data;
  const choices = useMemo(() => (d ? branchChoices(d.local ?? [], d.remote ?? [], filter) : []), [d, filter]);
  const elsewhere = new Set<string>(d?.openElsewhere ?? []);
  return (
    <Modal title={tr("ブランチ", "Branch")} onClose={onClose} wide>
      <ErrorBox error={q.error} onRetry={q.reload} />
      <div className="field">
        <span className="field-label">{tr("新規", "New branch")}</span>
        <div className="row branch-new">
          <input className="mono" value={newName} placeholder="fix/login" spellCheck={false} onChange={(e) => setNewName(e.target.value)} />
          <select value={start} onChange={(e) => setStart(e.target.value)} title={tr("分岐元", "Branch from")}>
            <option value="">{d?.current ?? "HEAD"}</option>
            {d?.defaultBase && <option value={d.defaultBase}>{d.defaultBase}</option>}
            {(d?.local ?? []).slice(0, 50).map((b: string) => (
              <option key={b} value={b}>
                {b}
              </option>
            ))}
          </select>
          <Button variant="primary" disabled={!newName.trim()} onClick={() => onRun("create_branch", { name: newName.trim(), start, switch: true })}>
            {tr("作成", "Create")}
          </Button>
        </div>
      </div>
      <div className="field">
        <span className="field-label"><Hint text={tr("未コミットの変更は持ち越します。ぶつかる場合は切り替えません", "Uncommitted changes are carried over. Doesn't switch if they conflict")}>{tr("切替", "Switch")}</Hint></span>
        <input ref={input} value={filter} placeholder={tr("検索", "Search")} spellCheck={false} onChange={(e) => setFilter(e.target.value)} />
      </div>
      {!d && !q.error && <Spinner />}
      <div className="branch-list">
        {choices.slice(0, 200).map((b) => (
          <button
            key={b.name}
            className={`picker-item ${b.name === d?.current ? "on" : ""}`}
            disabled={b.name === d?.current || elsewhere.has(b.name)}
            title={elsewhere.has(b.name) ? tr("別の作業フォルダで開いているため切り替えられません", "Can't switch: it's open in another working folder") : undefined}
            onClick={() => onRun("switch", { branch: b.name })}
          >
            <Icon name="branch" size={13} />
            <span className="mono grow ellipsis">{b.name}</span>
            {b.name === d?.current && <Pill tone="teal">{tr("現在", "Current")}</Pill>}
            {b.remoteOnly && <Pill>origin</Pill>}
            {elsewhere.has(b.name) && <Pill>{tr("使用中", "In use")}</Pill>}
          </button>
        ))}
      </div>
    </Modal>
  );
}

function RefDialog({ op, workspaceId, repo, current, onClose, onRun }: { op: "merge" | "rebase"; workspaceId: string; repo?: string; current: string | null; onClose: () => void; onRun: (ref: string) => void }) {
  const q = useQuery<any>([], () => call("git_branches", { workspaceId, repo: repo ?? null }), [workspaceId, repo]);
  const [ref, setRef] = useState("");
  const d = q.data;
  const opts: string[] = d ? [...(d.defaultBase ? [d.defaultBase] : []), ...(d.local ?? []), ...(d.remote ?? [])].filter((b, i, a) => b !== current && a.indexOf(b) === i) : [];
  return (
    <Modal
      title={op === "merge" ? tr(`${current ?? "HEAD"} へ merge`, `Merge into ${current ?? "HEAD"}`) : tr(`${current ?? "HEAD"} を rebase`, `Rebase ${current ?? "HEAD"}`)}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button variant="primary" disabled={!ref} onClick={() => onRun(ref)}>
            {op === "merge" ? "merge" : "rebase"}
          </Button>
        </>
      }
    >
      <ErrorBox error={q.error} onRetry={q.reload} />
      <select value={ref} onChange={(e) => setRef(e.target.value)} aria-label={op === "merge" ? tr("mergeするブランチ", "Branch to merge") : tr("rebase先", "Rebase onto")}>
        <option value="">{tr("ブランチ", "Branch")}</option>
        {opts.slice(0, 300).map((b) => (
          <option key={b} value={b}>
            {b}
          </option>
        ))}
      </select>
    </Modal>
  );
}
