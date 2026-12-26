// 本線で試す（DEC-20261203-try-on-main-clone）の確認・帯と、チャットのペインのターミナルのボタン（DEC-20261212-shell-beside-chat）。
// Git の操作バー（GitBar）とチャットのペイン（RunPane）の両方から使う。
import { tr } from "../../../shared/i18n";
import { useState } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { useUi } from "../../../app/navigation/store";
import { useQuery } from "../../../shared/api/useQuery";
import { Button, Icon } from "../../../shared/ui";
import { PaneMenu, type PaneCtx } from "../../workspace/PaneTools";
import type { PaneMenuEntry } from "../../workspace/paneMenu";
import { openShellBeside } from "../../workspace/actions";
import { wsApply } from "../../workspace/store";
import * as L from "../../workspace/layout";
import { ConfirmModal, type Confirm } from "../approvals/ConfirmModal";

/** main_test_status（main_test_repos では repo・shellTarget も付く） */
export type MainTest = any;

/** 持ち込む（持ち込み中なら置き換える）前の確認 */
export function startConfirm(m: MainTest, run: () => void): Confirm {
  const ret = m.active ? m.active.returnBranch : m.main.branch;
  return {
    title: m.active ? tr("本線のクローンを今の状態に置き換えますか？", "Replace the main clone with the current state?") : tr("本線で試しますか？", "Test in the main clone?"),
    message: tr(
      `本線のクローン ${m.main.display} を、この作業フォルダの今の状態（未コミット・未追跡を含む）に切り替えます（detached）。作業フォルダは変えません。\n終わったら「本線を戻す」で ${ret ?? "元のコミット"} へ戻します。`,
      `Switches the main clone ${m.main.display} to this working folder's current state, including uncommitted and untracked changes (detached). The working folder isn't changed.\nWhen you're done, Restore main puts it back on ${ret ?? "its original commit"}.`,
    ),
    label: m.active ? tr("置き換える", "Replace") : tr("持ち込む", "Bring in"),
    run,
  };
}

/** 本線を戻す前の確認 */
export function endConfirm(m: MainTest, run: () => void): Confirm {
  return {
    title: tr("本線を戻しますか？", "Restore main?"),
    message: tr(`本線のクローン ${m.main.display} を ${m.active?.returnBranch ?? "持ち込む前のコミット"} へ戻します。`, `Puts the main clone ${m.main.display} back on ${m.active?.returnBranch ?? "the commit before bringing work in"}.`),
    label: tr("本線を戻す", "Restore main"),
    run,
  };
}

/** 持ち込む・戻す。成功を知らせ、失敗は投げる */
export async function mainTestOp(op: "start" | "end", workspaceId: string, repo: string | null, forget = false): Promise<void> {
  const toast = useUi.getState().toast;
  const r = await call<any>(op === "start" ? "main_test_start" : "main_test_end", { workspaceId, repo, ...(op === "end" ? { forget } : {}) });
  if (op === "start") toast("success", r.refreshed ? tr("本線のクローンを今の状態に置き換えました", "Replaced the main clone with the current state") : tr("本線のクローンへ持ち込みました", "Brought the work into the main clone"));
  else toast("success", r.restored ? tr(`本線のクローンを ${r.branch ?? "元のコミット"} へ戻しました`, `Put the main clone back on ${r.branch ?? "its original commit"}`) : tr("記録を消しました", "Cleared the record"));
}

/** パスの最後のフォルダ名（帯では短く出し、全体はホバーで出す） */
const baseName = (p: string) => p.replace(/\/+$/, "").split("/").pop() || p;

/** 本線で試している間の表示（DEC-20261203-try-on-main-clone）。作業フォルダ・本線のクローンのどちらから見ても出す。onShell があれば本線のシェルへのボタンも出す（DEC-20261212-shell-beside-chat） */
export function MainTestNotice({ m, busy, onStart, onEnd, onShell }: { m: MainTest; busy: boolean; onStart: () => void; onEnd: (forget: boolean) => void; onShell?: () => void }) {
  const a = m.active;
  const repo = m.repo ? `${m.repo}: ` : "";
  const text = m.isMain
    ? tr(`${repo}${a.sourceDisplay}（${a.sourceBranch ?? "—"}）を持ち込み中・戻す先 ${a.returnBranch ?? "—"}`, `${repo}Brought in from ${a.sourceDisplay} (${a.sourceBranch ?? "—"}), restores to ${a.returnBranch ?? "—"}`)
    : a.fromThis
      ? tr(`${repo}本線で試しています：${baseName(m.main.display)}`, `${repo}Testing in main: ${baseName(m.main.display)}`)
      : tr(`${repo}本線に別の作業フォルダを持ち込み中：${a.sourceDisplay}（${a.sourceBranch ?? "—"}）`, `${repo}Main has another working folder brought in: ${a.sourceDisplay} (${a.sourceBranch ?? "—"})`);
  return (
    <div className="notice notice-amber small row row-wrap main-test-notice">
      <span className="grow main-test-text" title={[m.main.display, ...(m.endBlockers ?? []), ...(m.moved ? [tr("本線が持ち込んだ状態から別の所へ移っています", "The main clone has moved away from the brought-in state")] : [])].join("\n")}>
        {text}
      </span>
      {onShell && (
        <Button size="sm" icon="terminal" disabled={busy} onClick={onShell} title={tr(`本線のクローン ${m.main.display} でシェルを右に開きます（開いていればそこへ移ります）`, `Opens a shell in the main clone ${m.main.display} on the right (or goes to the open one)`)}>
          {tr("本線のシェル", "Main shell")}
        </Button>
      )}
      {!m.isMain && !m.moved && (
        <Button size="sm" disabled={busy || !m.canStart} onClick={onStart} title={(m.startBlockers ?? []).join("\n") || undefined}>
          {a.fromThis ? tr("最新を持ち込む", "Bring in latest") : tr("こちらに置き換える", "Replace with this")}
        </Button>
      )}
      {m.moved ? (
        <Button size="sm" disabled={busy} onClick={() => onEnd(true)} title={tr("本線には触れません", "Doesn't touch the main clone")}>
          {tr("記録だけ消す", "Clear record")}
        </Button>
      ) : (
        <Button size="sm" variant="primary" disabled={busy || !m.canEnd} onClick={() => onEnd(false)} title={(m.endBlockers ?? []).join("\n") || undefined}>
          {tr("本線を戻す", "Restore main")}
        </Button>
      )}
      {(m.endBlockers?.length > 0 || (!m.isMain && !m.moved && a.fromThis && m.startBlockers?.length > 0)) && (
        <div className="small main-test-why">{[...new Set<string>([...(m.endBlockers ?? []), ...(a.fromThis ? m.startBlockers ?? [] : [])])].join("\n")}</div>
      )}
    </div>
  );
}

/** セッションの作業場所のリポジトリごとの「本線で試す」状態。Git でない・本線が見つからないときは空 */
export function useMainTests(workspaceId: string) {
  return useQuery<MainTest[]>(["mainTests"], () => call<MainTest[]>("main_test_repos", { workspaceId }).catch(() => []), [workspaceId]);
}

/** 本線で試す操作の状態（確認・実行中）。チャットのペインの帯とターミナルのボタンで共有する */
export function useMainTestActions(workspaceId: string, reload: () => void) {
  const toast = useUi((s) => s.toast);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  const op = async (kind: "start" | "end", m: MainTest, forget = false, then?: () => void) => {
    setBusy(true);
    try {
      await mainTestOp(kind, workspaceId, m.repo ?? null, forget);
      then?.();
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
      reload();
    }
  };
  /** 持ち込む（確認のあと）。then は持ち込めたあと（本線のシェルを開く等） */
  const start = (m: MainTest, then?: () => void) => {
    if (!m.canStart) return toast("error", (m.startBlockers ?? []).join("\n") || tr("持ち込めません", "Can't bring work in"));
    setConfirm(startConfirm(m, () => void op("start", m, false, then)));
  };
  const end = (m: MainTest, forget: boolean) => (forget ? void op("end", m, true) : setConfirm(endConfirm(m, () => void op("end", m))));
  const modal = confirm && <ConfirmModal c={confirm} onClose={() => setConfirm(null)} />;
  return { busy, start, end, modal };
}

/**
 * チャットのペインの見出しのターミナル（DEC-20261212-shell-beside-chat）。押すと作業フォルダのシェルを右に開く（同じタブにあればそこへ移る）。
 * ▾ には新しいシェルと、作業フォルダ（worktree）なら「本線で試して開く」「本線のシェル」を出す。
 */
export function TerminalButton({ ctx, runId, tests, actions, onOpen }: { ctx: PaneCtx; runId: string; tests: MainTest[]; actions: ReturnType<typeof useMainTestActions>; /** ▾ を開くとき（本線の状態を読み直す） */ onOpen?: () => void }) {
  const target = `run:${runId}`;
  const focusHere = () => wsApply((ws) => L.focusPane(ws, ctx.tabId, ctx.paneId));
  const open = (t: string, fresh = false) => {
    focusHere();
    void openShellBeside(t, { fresh });
  };
  const items: PaneMenuEntry[] = [
    { label: tr("作業フォルダのシェル", "Shell in the working folder"), icon: "terminal", hint: "⌥⌘T", onClick: () => open(target) },
    { label: tr("新しいシェル", "New shell"), icon: "plus", onClick: () => open(target, true) },
  ];
  const wt = tests.filter((m) => !m.isMain);
  if (wt.length) items.push("sep");
  for (const m of wt) {
    const name = m.repo ? tr(`（${m.repo}）`, ` (${m.repo})`) : "";
    const nameEn = name;
    if (m.active?.fromThis) {
      items.push({ label: tr(`本線のシェル${name}`, `Main shell${nameEn}`), icon: "terminal", title: m.main.display, onClick: () => open(m.shellTarget) });
      items.push({ label: tr(`最新を持ち込んで開く${name}`, `Bring in latest and open${nameEn}`), icon: "refresh", title: (m.startBlockers ?? []).join("\n") || m.main.display, onClick: () => actions.start(m, () => open(m.shellTarget)) });
    } else {
      items.push({
        label: tr(`本線で試して開く${name}`, `Test in main and open${nameEn}`),
        icon: "play",
        title: (m.startBlockers ?? []).join("\n") || tr(`今の状態を本線のクローン ${m.main.display} へ持ち込み、そこでシェルを開きます（docker などのテスト用）`, `Brings the current state into the main clone ${m.main.display} and opens a shell there (for tests such as docker)`),
        onClick: () => actions.start(m, () => open(m.shellTarget)),
      });
    }
  }
  return (
    <div className="openin term-button">
      <button className="iconbtn openin-main" title={tr("作業フォルダのシェルを右に開く（⌥⌘T）。開いていればそこへ移ります", "Open a shell in the working folder on the right (⌥⌘T). Goes to it if it's already open")} aria-label={tr("シェル", "Shell")} onClick={() => open(target)}>
        <Icon name="terminal" size={14} />
      </button>
      <PaneMenu items={items} icon="chevron" className="openin-caret" onOpen={onOpen} label={tr("シェルの開き方", "How to open a shell")} />
    </div>
  );
}
