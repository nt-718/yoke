// yoke-cli の確認（docs/15-cli-control-plan.md）。yoke が起動したセッションの中から
// 起動・送信・停止・再開、スキルの配置、エージェントやルールの変更（DEC-20261129-confirm-agent-rule-changes）、プロジェクトの追加（DEC-20261129-assistant-add-project）、シェル・エディタ・外部アプリを開く操作（DEC-20261129-assistant-open-and-read）が呼ばれたとき、人が許可するまで本体は実行しない。
import { labels, tr } from "../../shared/i18n";
import { useState, type ReactNode } from "react";
import { PermissionNotes } from "../../shared/PermissionNotes";
import { call, errorMessage } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { useQuery } from "../../shared/api/useQuery";
import { Button, KV, LineDiffView, Modal, Pill } from "../../shared/ui";

interface Pending {
  id: string;
  runId: string;
  runLabel: string;
  taskTitle: string;
  agentId: string | null;
  agentName: string | null;
  method: string;
  summary: string;
  usesCliQuota: boolean;
  note: string;
  createdAt: string;
  timeoutSec: number;
  /** エージェントの設定・ルールの変更内容（行差分） */
  diff?: any;
  /** 権限に関わる引数の注意 */
  warnings?: { severity: string; message: string }[];
  /** 内容の内訳（見出しと値） */
  details?: [string, string][];
  /** 「以後確認しない」を選べるか */
  rememberable?: boolean;
  /** 記憶する範囲：開くだけの操作（DEC-20261129-assistant-open-and-read）か、起動・送信など */
  rememberScope?: "open" | "act";
}

const METHOD_LABEL: Record<string, string> = labels(() => ({
  session_launch: tr("セッションの起動", "Launch a session"),
  session_resume: tr("セッションの再開", "Resume a session"),
  session_resume_interrupted: tr("途切れたセッションの再開", "Resume interrupted sessions"),
  session_send: tr("依頼の送信", "Send a request"),
  session_stop: tr("セッションの停止", "Stop a session"),
  agent_import: tr("エージェントの登録・変更", "Add or change an agent"),
  agent_archive: tr("エージェントのアーカイブ", "Archive an agent"),
  agent_restore: tr("エージェントのアーカイブを戻す", "Restore an archived agent"),
  project_add: tr("プロジェクトの追加", "Add a project"),
  project_add_repos: tr("リポジトリの追加", "Add repositories"),
  project_update: tr("プロジェクトの変更", "Change a project"),
  shell_open: tr("シェルを開く", "Open a shell"),
  editor_open: tr("エディタを開く", "Open an editor"),
  app_open: tr("外部アプリで開く", "Open in an external app"),
  knowledge_import: tr("ルールの保存", "Save a rule"),
  skill_deploy_apply: tr("スキルの配置", "Deploy a skill"),
  skill_undeploy: tr("スキルの配置の解除", "Undeploy a skill"),
  skill_toggle_apply: tr("スキルの有効/無効", "Enable or disable a skill"),
  skill_save_file: tr("スキルのファイルの保存", "Save a skill file"),
}));

const REMEMBER = labels(() => ({
  open: {
    label: tr("開く操作を常に許可", "Always allow opening"),
    title: tr("このエージェントがシェル・エディタ・外部アプリを開く操作は、以後確認しません。起動・送信などは今までどおり確認します", "You won't be asked again when this agent opens shells, editors, or external apps. Launching, sending, and so on still ask"),
  },
  act: {
    label: tr("常に許可", "Always allow"),
    title: tr("このエージェントからの起動・送信・停止・再開などは、以後確認しません。シェル・エディタ・外部アプリを開く操作は別に確認します", "You won't be asked again when this agent launches, sends, stops, resumes, and so on. Opening shells, editors, or external apps is asked separately"),
  },
}));

/** App に1つだけ置く。確認待ちを古い順に1件ずつ出す。 */
export function ControlConfirmHost() {
  const pending = useQuery(["control_confirm"], () => call<Pending[]>("control_confirm_list"), []);
  const first = pending.data?.[0];
  return first ? <ConfirmDialog key={first.id} p={first} rest={(pending.data?.length ?? 1) - 1} /> : null;
}

function ConfirmDialog({ p, rest }: { p: Pending; rest: number }) {
  const toast = useUi((s) => s.toast);
  const [busy, setBusy] = useState(false);
  const answer = async (allow: boolean, remember: boolean) => {
    setBusy(true);
    try {
      await call("control_confirm_answer", { id: p.id, allow, remember });
    } catch (e) {
      toast("error", errorMessage(e));
      setBusy(false);
    }
  };
  const from = p.agentName ? tr(`${p.agentName}（${p.runLabel}）`, `${p.agentName} (${p.runLabel})`) : p.runLabel;
  return (
    <Modal
      title={tr("操作の許可", "Allow operation")}
      wide={!!p.diff}
      onClose={() => void answer(false, false)}
      footer={
        <>
          <Button disabled={busy} onClick={() => answer(false, false)}>
            {tr("拒否", "Deny")}
          </Button>
          <div className="spacer" />
          {p.agentId && p.rememberable && (
            <Button disabled={busy} onClick={() => answer(true, true)} title={tr(`${REMEMBER[p.rememberScope ?? "act"].title}（設定で取り消せます）`, `${REMEMBER[p.rememberScope ?? "act"].title} (you can revoke this in Settings)`)}>
              {REMEMBER[p.rememberScope ?? "act"].label}
            </Button>
          )}
          <Button variant="primary" disabled={busy} onClick={() => answer(true, false)}>
            {tr("許可", "Allow")}
          </Button>
        </>
      }
    >
      <KV
        items={[
          [tr("要求元", "Requested by"), from],
          [tr("操作", "Operation"), METHOD_LABEL[p.method] ?? p.method],
          [tr("内容", "Details"), p.summary],
          ...(p.details ?? []).map(([k, v]): [string, ReactNode] => [k, <span style={{ whiteSpace: "pre-line" }}>{v}</span>]),
          [tr("タスク", "Task"), p.taskTitle],
        ]}
      />
      <PermissionNotes notes={p.warnings ?? []} />
      {p.diff && (
        <div className="confirm-diff">
          <LineDiffView diff={p.diff} />
        </div>
      )}
      {p.usesCliQuota && (
        <div className="notice small">
          <Pill tone="amber">{tr("利用枠", "Usage limits")}</Pill> {p.note}
        </div>
      )}
      <p className="muted small">
        <span title={tr("時間切れ・閉じる・Esc は拒否になります", "Timing out, closing, or pressing Esc denies it")}>{tr(<>{p.timeoutSec}秒で拒否</>, <>Denied automatically in {p.timeoutSec}s</>)}</span>
        {rest > 0 ? tr(` ・ ほか ${rest}`, ` · ${rest} more`) : ""}
      </p>
    </Modal>
  );
}
