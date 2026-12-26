import { labels, tr } from "../i18n";
import { useEffect, useState, type ReactNode } from "react";
import { errorMessage, IpcError } from "../api/ipc";
import { Icon } from "./Icon";
import { Spinner } from "./Spinner";
import { Button } from "./Button";

export function Pill({ tone = "muted", children, title }: { tone?: string; children: ReactNode; title?: string }) {
  return (
    <span className={`pill pill-${tone}`} title={title}>
      {children}
    </span>
  );
}

/** live：いま動いている（脈打つ）。DEC-20261202-live-activity-in-overview */
export function StatusDot({ tone, live }: { tone: string; live?: boolean }) {
  return <span className={`dot dot-${tone}${live ? " dot-live" : ""}`} aria-hidden="true" />;
}

/** ブランチ名をシェルのプロンプト風に示す（git:(branch)）。 */
export function Branch({ children }: { children: ReactNode }) {
  return (
    <span className="git-branch">
      <span className="git-branch-mark">git:(</span>
      {children}
      <span className="git-branch-mark">)</span>
    </span>
  );
}

export function Card({ title, actions, children, className }: { title?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`card ${className ?? ""}`}>
      {(title || actions) && (
        <header className="card-head">
          <h3>{title}</h3>
          {actions && <div className="card-actions">{actions}</div>}
        </header>
      )}
      <div className="card-body">{children}</div>
    </section>
  );
}

export function Empty({ title, children, action }: { title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="empty">
      <div className="empty-title">{title}</div>
      {children && <div className="empty-text">{children}</div>}
      {action && <div className="empty-action">{action}</div>}
    </div>
  );
}

const ERROR_HINT: Record<string, string> = labels(() => ({
  CONFLICT: tr("他の操作と競合しました。最新の内容を確認してください。", "This conflicts with another change. Check the latest content."),
  UNSUPPORTED: tr("この環境・CLIでは対応していません。", "Not supported in this environment or CLI."),
  AUTH_REQUIRED: tr("CLI側で認証が必要です。該当ターミナルで操作してください。", "The CLI needs authentication. Complete it in that terminal."),
  NOT_FOUND: tr("対象が見つかりません。", "The target was not found."),
  VALIDATION: tr("入力内容を確認してください。", "Check what you entered."),
  PROCESS_FAILED: tr("プロセスの起動・操作に失敗しました。", "Failed to start or control the process."),
  IO: tr("ファイル操作に失敗しました。", "A file operation failed."),
  INTERNAL: tr("内部エラーが発生しました。", "An internal error occurred."),
}));

export function ErrorBox({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  if (!error) return null;
  const code = error instanceof IpcError ? error.code : "INTERNAL";
  return (
    <div className="errorbox" role="alert">
      <Icon name="alert" />
      <div>
        <div className="errorbox-msg">{errorMessage(error)}</div>
        <div className="errorbox-hint">
          {ERROR_HINT[code]} {error instanceof IpcError && error.error.detailId ? tr(`（詳細ID: ${error.error.detailId}）`, `(Detail ID: ${error.error.detailId})`) : ""}
        </div>
      </div>
      {onRetry && (
        <Button size="sm" onClick={onRetry} icon="refresh">
          {tr("再試行", "Retry")}
        </Button>
      )}
    </div>
  );
}

/** 読込中表示。長引いたら「時間がかかっています」と出し、無限スケルトンにしない。 */
export function Loading({ label = tr("読み込み中", "Loading") }: { label?: string }) {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setSlow(true), 4000);
    return () => clearTimeout(t);
  }, []);
  return (
    <div className="loading">
      <Spinner /> {slow ? tr(`${label}（時間がかかっています）`, `${label} (taking longer than usual)`) : label}
    </div>
  );
}
