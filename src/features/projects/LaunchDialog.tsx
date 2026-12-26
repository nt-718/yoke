// 起動ダイアログ：CLI・エージェント（プロファイル）・作業ディレクトリ（既存/新規worktree）・連携 → 起動計画のプレビュー → 起動。
// CLIが未検出なら、その場で検出・指定できるようにし、設定画面へ寄り道しても元の作業へ戻れるようにする。
// 連携（hooks・status line・OpenTelemetry）は既定のままで使えるため「詳細設定」にまとめる。
import { useEffect, useRef, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi, type LaunchInitial } from "../../app/navigation/store";
import { Button, ErrorBox, Field, Hint, Icon, KV, Modal, Pill, Toggle } from "../../shared/ui";
import { PermissionNotes, splitIssues } from "../../shared/PermissionNotes";
import { ADAPTER } from "../../shared/format";
import { ResolvedTable } from "../agents/resolved";
import { skipsProjectContext, skipsProjectNote } from "../context/cliContext";
import { ContextEstimate } from "../context/ContextEstimate";
import { autocompactLabel } from "../context/autocompact";
import { knowledgeSummary } from "../context/knowledgeSummary";
import { CreateUnit } from "./UnitPanel";
import { SESSION_NAME_MAX } from "../sessions/RenameSession";
import { onMainClone, previousRuns, quickLaunchBlockers } from "./quickLaunch";
import { plural, tr } from "../../shared/i18n";
import { INTEGRATION_HINT, INTEGRATION_LABEL, INTEGRATION_SCOPE } from "../../shared/integration";
import { modeLabel } from "../sessions/switchModes";
import { sessionNavTarget } from "../workspace/store";
import { useDialogDrafts } from "./dialogDrafts";
import { ManagedFields } from "../executions/ManagedFields";
import { startPlan } from "../executions/start";
import type { ManagedPolicy } from "../executions/model";

const INSTALL_URL: Record<string, string> = { claude_code: "https://code.claude.com/docs", codex: "https://developers.openai.com/codex" };

export function LaunchDialog({ task, resumeSessionId, defaultUnitId, initial, onClose, onLaunched }: { task: any; resumeSessionId?: string; defaultUnitId?: string; initial?: LaunchInitial; onClose: () => void; onLaunched?: (runId: string) => void }) {
  const navigate = useUi((s) => s.navigate);
  const toast = useUi((s) => s.toast);
  // 起動・再開の完了時も、ダイアログを開いたページのペインへ戻す。
  const [sourcePane] = useState(sessionNavTarget);
  const agents = useQuery(["agents"], () => call<any[]>("agent_list"), []);
  const profiles = useQuery(["profiles"], () => call<any[]>("profile_list"), []);
  const worktrees = useQuery(["worktrees"], () => call<any[]>("worktree_list", { projectId: task.projectId }), [task.projectId]);
  // 複数リポジトリを含むフォルダ（例: ~/dev/main）なら、テーマ（リポジトリ・ブランチを選んだworktreeのまとまり）を起動先に選べる
  const project = useQuery(["projects"], () => call<any>("project_get", { id: task.projectId }), [task.projectId]);
  const projRepos: any[] = project.data?.repos ?? [];
  const isContainer = projRepos.length >= 2;
  // テーマは「新しい作業」で単一リポジトリのプロジェクトにも作れる（DEC-20261126-new-work）ため、プロジェクトの種類によらず読む
  const units = useQuery(["units"], () => call<any>("unit_list", { projectId: task.projectId }).catch(() => null), [task.projectId]);
  const singleUnits: any[] = isContainer ? [] : (units.data?.units ?? []).filter((u: any) => u.exists);
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  const [adapter, setAdapter] = useState<string>("claude_code");
  // 初期値はタスクの起動の設定のエージェント（DEC-20261205-task-agent-model-mode。会話の再開は除く）
  const [profileId, setProfileId] = useState<string>(initial?.profileId ?? (resumeSessionId ? "" : (task.launch?.profileId ?? "")));
  // 起動するエージェント（セッション）の名前。任意。タブ・ペイン・一覧に表示する（起動後も変更可）。
  // エージェント定義を選んだら、名前を手で変えていない限りその名前を入れる
  // 閉じても書きかけを残し、次に開いたときに戻す（DEC-20261206-keep-dialog-drafts。会話の再開は依頼文を送らないので対象外）
  const [kept] = useState(() => (resumeSessionId ? undefined : useDialogDrafts.getState().launch[task.id]));
  const [sessionName, setSessionName] = useState(kept?.sessionName ?? "");
  const nameTouched = useRef(kept?.sessionName != null);
  const [ws, setWs] = useState<string>(initial?.workspace ?? "project");
  const [integ, setInteg] = useState<any>(null);
  const [allowOtel, setAllowOtel] = useState(false);
  // 依頼文を最初のメッセージとして起動時の引数で渡す（DEC-20261126-request-as-first-message）。再開は同じ会話の続きなので送らない
  const [sendPrompt, setSendPrompt] = useState(!resumeSessionId);
  // 管理実行で始める（DEC-20261226-task-orchestration）。会話の再開では選べない
  const [managed, setManaged] = useState<ManagedPolicy | null>(initial?.managed ?? null);
  // 管理実行では、頼むことがそのまま依頼の原文になる（送らない選択はない）
  const sends = !resumeSessionId && (sendPrompt || !!managed);
  const savedObjective: string = task.objective ?? "";
  const hasObjective = savedObjective.trim() !== "";
  // 依頼文が空なら、その場で書いてタスクの目的として保存できる
  const [draftObjective, setDraftObjective] = useState(kept?.objective ?? "");
  const [nameEdited, setNameEdited] = useState(kept?.sessionName != null);
  // タスクへ保存した依頼文（同じ内容のあいだは書きかけとして残さない）
  const [savedText, setSavedText] = useState<string | null>(null);
  useEffect(() => {
    if (resumeSessionId) return;
    const objective = hasObjective || draftObjective === savedText ? "" : draftObjective;
    useDialogDrafts.getState().saveLaunch(task.id, { objective, sessionName: nameEdited ? sessionName : null, taskTitle: task.title ?? "" });
  }, [draftObjective, savedText, sessionName, nameEdited, hasObjective, resumeSessionId, task.id, task.title]);
  const saveObjective = async () => {
    const cur = await call<any>("task_get", { id: task.id });
    await call("task_update", { id: task.id, expectedRevision: cur.revision, patch: { objective: draftObjective.trim() } });
    setSavedText(draftObjective);
  };
  const [preview, setPreview] = useState<any>(null);
  const [err, setErr] = useState<unknown>(null);
  const [newUnit, setNewUnit] = useState(false);
  // 前回このタスクで使ったテーマを既定にする（ユーザーが選び直していなければ）
  const wsTouched = useRef(!!initial?.workspace);
  // なければプロジェクトの既定の作業フォルダ（DEC-20261203-read-only-main-clone）。会話の再開は前回のフォルダに結び付くので使わない
  const lastUnit: string | undefined = defaultUnitId ?? (task.sessions ?? []).find((r: any) => r.unitId)?.unitId ?? (resumeSessionId ? undefined : units.data?.homeUnitId ?? undefined);
  useEffect(() => {
    if (wsTouched.current || !lastUnit) return;
    if ((units.data?.units ?? []).some((u: any) => u.id === lastUnit)) setWs(`unit:${lastUnit}`);
  }, [units.data, lastUnit]);
  const chooseWs = (v: string) => {
    wsTouched.current = true;
    if (v === "__newunit") setNewUnit(true);
    else {
      setWs(v);
      setPreview(null);
    }
  };
  const [profilePolicy, setProfilePolicy] = useState<"snapshot" | "current">("snapshot");
  const integration = integ ?? settings.data?.defaultIntegration ?? { activityEvents: true, statusline: true, telemetry: true, statuslineMode: "wrap" };
  const profile = (profiles.data ?? []).find((p) => p.id === profileId);
  // 選んだ状態で開いたとき（DEC-20261129-assistant-screen-control）も、エージェントの名前を入れる
  useEffect(() => {
    if (initial?.profileId && profile?.id === initial.profileId && !nameTouched.current) setSessionName(profile.name.slice(0, SESSION_NAME_MAX));
  }, [profile?.id]); // eslint-disable-line react-hooks/exhaustive-deps
  // エージェントを選んだ場合はエージェントのCLIを使う
  const effAdapter: string = profile?.config?.adapter ?? adapter;
  const usable = (a: any) => a.selected && a.exists;
  const exe = (agents.data ?? []).find((a) => a.adapter === effAdapter && usable(a));
  const other = (agents.data ?? []).find((a) => a.adapter !== effAdapter && usable(a));
  const [detecting, setDetecting] = useState(false);
  const autoDetected = useRef(false);
  const detect = async () => {
    setDetecting(true);
    try {
      await call("agent_detect");
      agents.reload();
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setDetecting(false);
    }
  };
  // 初回（まだ一度も検出していない）は、その場で検出する
  useEffect(() => {
    if (agents.data && agents.data.length === 0 && !autoDetected.current) {
      autoDetected.current = true;
      void detect();
    }
  }, [agents.data]); // eslint-disable-line react-hooks/exhaustive-deps
  const cliMissing = !!agents.data && !exe;

  const request = () => ({
    taskId: task.id,
    adapter: resumeSessionId ? undefined : profileId ? undefined : adapter,
    profileId: profileId || null,
    workspace: ws === "project" ? { kind: "project" } : ws.startsWith("unit:") ? { kind: "unit", id: ws.slice(5) } : ws.startsWith("repo:") ? { kind: "repo", repo: ws.slice(5) } : { kind: "worktree", id: ws },
    integration: profileId || resumeSessionId ? undefined : integration,
    allowOtelOverride: allowOtel,
    resumeSessionId: resumeSessionId ?? null,
    profilePolicy,
    // ""は名前なし（エージェントの名前も付けない）
    sessionName: resumeSessionId ? undefined : sessionName.trim(),
    initialPrompt: !resumeSessionId && sendPrompt,
    ...(managed && !resumeSessionId ? { managed } : {}),
    rows: 40,
    cols: 140,
  });

  const plan = async () => {
    setErr(null);
    try {
      if (sends && !hasObjective && draftObjective.trim()) await saveObjective();
      setPreview(await call("session_plan_launch", { request: request() }));
    } catch (e) {
      setErr(e);
    }
  };
  /**
   * 「起動」（DEC-20261128-stress-free-usability）：計画して、確認が要る点がなければそのまま起動する。あれば起動内容を見せて止まる。
   * 起動内容を先に見たいときは「起動内容を確認」（従来の2段階）。
   */
  const startNow = async () => {
    setErr(null);
    try {
      if (sends && !hasObjective && draftObjective.trim()) await saveObjective();
      const p = await call<any>("session_plan_launch", { request: request() });
      const why = quickLaunchBlockers(p, sends && (hasObjective || draftObjective.trim() !== ""));
      if (why.length > 0) {
        setPreview(p);
        toast("info", tr(`起動内容を確認してください：${why[0]}`, `Review the launch details: ${why[0]}`));
        return;
      }
      await launch(p);
    } catch (e) {
      setErr(e);
    }
  };
  const launch = async (p: any = preview) => {
    try {
      const r = await startPlan(p);
      if (!resumeSessionId) useDialogDrafts.getState().clearLaunch(task.id);
      onClose();
      // 再開元が会話のペインなら呼び出し側、ページなら開始元のペインに開く。
      // 再開した会話の前のrunを表示中なら、そのペインで続ける（DEC-20261205-resume-in-previous-view）
      if (onLaunched) onLaunched(r.runId);
      else navigate({ screen: "session", id: r.runId }, sourcePane, resumeSessionId ? previousRuns(task, resumeSessionId) : undefined);
    } catch (e) {
      setErr(e);
      setPreview(null);
      toast("error", errorMessage(e));
    }
  };
  const reset = () => setPreview(null);
  return (
    <Modal
      wide={!!preview}
      title={resumeSessionId ? tr("再開", "Resume") : tr("開始", "Start")}
      onClose={onClose}
      footer={
        <>
          {!preview && (cliMissing || detecting) && <span className="dim small grow">{detecting ? tr("検出中…", "Detecting…") : ""}</span>}
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          {!preview ? (
            <>
              <Button onClick={plan} disabled={cliMissing || detecting || !agents.data}>
                {tr("確認", "Review")}
              </Button>
              <Button variant="primary" icon="play" onClick={startNow} disabled={cliMissing || detecting || !agents.data} busyLabel={tr("起動中…", "Starting…")}>
                {resumeSessionId ? tr("再開", "Resume") : tr("開始", "Start")}
              </Button>
            </>
          ) : (
            <Button variant="primary" icon="play" onClick={() => launch()} busyLabel={tr("起動中…", "Starting…")}>
              {tr("開始", "Start")}
            </Button>
          )}
        </>
      }
    >
      {initial?.by && <div className="notice notice-amber small">{tr(<>入力：{initial.by}</>, <>Filled in by: {initial.by}</>)}</div>}
      <ErrorBox error={err} />
      {!preview && cliMissing && !detecting && (
        <CliSetup
          adapter={effAdapter}
          other={profileId || resumeSessionId ? undefined : other}
          onDetect={detect}
          onUseOther={() => {
            setAdapter(other.adapter);
            reset();
          }}
          onRegistered={() => agents.reload()}
          task={task}
          onClose={onClose}
        />
      )}
      {!preview && (
        <div>
          <div>
            {!resumeSessionId && (
              <>
                <Field label={tr("エージェント", "Agent")} note={[profile?.config?.summary?.trim(), skipsProjectContext(profile?.config) && skipsProjectNote()].filter(Boolean).join(" · ") || undefined}>
                  <select
                    value={profileId}
                    onChange={(e) => {
                      const id = e.target.value;
                      setProfileId(id);
                      if (!nameTouched.current) setSessionName((profiles.data ?? []).find((p) => p.id === id)?.name?.slice(0, SESSION_NAME_MAX) ?? "");
                      reset();
                    }}
                  >
                    <option value="">{tr("（なし）", "(None)")}</option>
                    {(profiles.data ?? []).map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.config?.icon ? `${p.config.icon} ` : ""}
                        {tr(<>{p.name}（{p.config?.adapter === "codex" ? "Codex" : "Claude Code"}）</>, <>{p.name} ({p.config?.adapter === "codex" ? "Codex" : "Claude Code"})</>)}
                      </option>
                    ))}
                  </select>
                </Field>
                <Field label={tr("名前", "Name")} hint={tr("タブに出す名前。空ならタスク名", "Shown on the tab. Uses the task name if empty")}>
                  <input
                    value={sessionName}
                    maxLength={SESSION_NAME_MAX}
                    placeholder={task.title}
                    onChange={(e) => {
                      nameTouched.current = true;
                      setNameEdited(true);
                      setSessionName(e.target.value);
                      reset();
                    }}
                  />
                </Field>
                <Field label="CLI" hint={exe ? `${exe.displayPath}\n${exe.version ?? tr("バージョン不明", "unknown version")}` : undefined} note={exe?.probeError ? <Pill tone="red">{tr("診断エラー", "Diagnostics error")}</Pill> : undefined}>
                  <select value={adapter} disabled={!!profileId} onChange={(e) => { setAdapter(e.target.value); reset(); }}>
                    <option value="claude_code">Claude Code</option>
                    <option value="codex">Codex</option>
                  </select>
                </Field>
              </>
            )}
            {resumeSessionId && (
              // 再開は前回と同じ設定が既定。変えたいときだけ開く（DEC-20261128-prune-weak-features）
              <details className="advanced" style={{ marginBottom: 10 }}>
                <summary>{tr("エージェントの設定", "Agent settings")}</summary>
                <select value={profilePolicy} onChange={(e) => { setProfilePolicy(e.target.value as any); reset(); }} aria-label={tr("エージェントの設定", "Agent settings")}>
                  <option value="snapshot">{tr("前回と同じ", "Same as last time")}</option>
                  <option value="current">{tr("今の設定", "Current settings")}</option>
                </select>
              </details>
            )}
            <Field label={tr("作業フォルダ", "Working folder")}>
              <select value={ws} onChange={(e) => chooseWs(e.target.value)}>
                {isContainer ? (
                  <>
                    {!project.data?.displayPath && (
                      <option value="project" disabled>
                        {tr("選択", "Select")}
                      </option>
                    )}
                    {(units.data?.units ?? []).filter((u: any) => u.exists).map((u: any) => (
                      <option key={u.id} value={`unit:${u.id}`}>
                        {tr(<>{u.slug}（{u.branchSummary ?? "—"}）</>, <>{u.slug} ({u.branchSummary ?? "—"})</>)}
                        {u.id === units.data?.homeUnitId && tr("・既定", " · default")}
                      </option>
                    ))}
                    <option value="__newunit">{tr("＋ 新規", "+ New")}</option>
                    {projRepos.map((r) => (
                      <option key={r.repo} value={`repo:${r.repo}`}>
                        {tr(<>{r.repo}（本線のクローン）</>, <>{r.repo} (main clone)</>)}
                      </option>
                    ))}
                    {project.data?.displayPath && <option value="project">{tr(<>{project.data.displayPath}（基準フォルダ）</>, <>{project.data.displayPath} (base folder)</>)}</option>}
                  </>
                ) : (
                  <>
                    {singleUnits.map((u: any) => (
                      <option key={u.id} value={`unit:${u.id}`}>
                        {tr(<>{u.slug}（{u.branchSummary ?? "—"}）</>, <>{u.slug} ({u.branchSummary ?? "—"})</>)}
                        {u.id === units.data?.homeUnitId && tr("・既定", " · default")}
                      </option>
                    ))}
                    <option value="project">{tr("本線のクローン", "Main clone")}</option>
                    {/* 以前の方式で作った作業フォルダ（DEC-20261128-prune-weak-features：新しくは作らない。残っているものは使える） */}
                    {(worktrees.data ?? []).filter((w) => w.exists).map((w) => (
                      <option key={w.id} value={w.id}>
                        {tr(<>{w.branch}（旧）</>, <>{w.branch} (old)</>)}
                      </option>
                    ))}
                    <option value="__newunit">{tr("＋ 新規", "+ New")}</option>
                  </>
                )}
              </select>
            </Field>
            {ws.startsWith("unit:") && (() => {
              const u = (units.data?.units ?? []).find((x: any) => `unit:${x.id}` === ws);
              return u ? (
                <div className="dim small" style={{ marginTop: -4, marginBottom: 10 }}>
                  {u.repos.map((r: any) => `${r.folder}: ${r.currentBranch ?? r.branch}`).join(tr("・", " · "))}
                  {u.focus && <div>{u.focus}</div>}
                </div>
              ) : null;
            })()}
            {/* 本線のクローン（それを含む基準フォルダも）で始めるときは、作業フォルダを勧める（DEC-20261203-try-on-main-clone） */}
            {!resumeSessionId && onMainClone(ws, projRepos.length) && (
              <div className="notice notice-amber small row" style={{ marginTop: -4, alignItems: "center", gap: 8 }}>
                <span className="grow">{tr("本線のクローンで作業します。変更するなら作業フォルダへ", "Works in the main clone. Use a working folder for changes")}</span>
                <Button size="sm" icon="plus" onClick={() => chooseWs("__newunit")}>
                  {tr("作業フォルダを作成", "Create working folder")}
                </Button>
              </div>
            )}
            {!resumeSessionId && <ManagedFields value={managed} onChange={(v) => { setManaged(v); reset(); }} />}
            {!resumeSessionId && (
              <div className="launch-prompt">
                <Toggle checked={sends} disabled={!!managed} onChange={(v) => { setSendPrompt(v); reset(); }} label={tr("頼むことを送る", "Send the request")} hint={tr("最初のメッセージとして送ります", "Sent as the first message")} />
                {sends &&
                  (hasObjective ? (
                    <div className="prompt-text small" title={tr("タスク詳細で編集できます", "You can edit it in the task details")}>
                      {savedObjective.trim()}
                    </div>
                  ) : (
                    <textarea rows={3} value={draftObjective} onChange={(e) => { setDraftObjective(e.target.value); reset(); }} placeholder={tr("頼むこと", "Request")} aria-label={tr("頼むこと", "Request")} />
                  ))}
              </div>
            )}
          </div>
          <div>
            {!profileId && !resumeSessionId && adapter === "claude_code" && (
              <details className="advanced">
                <summary>
                  <Hint text={INTEGRATION_SCOPE.launch}>{tr("計測", "Measurement")}</Hint> <span className="dim small">{integrationSummary(integration)}</span>
                </summary>
                <div className="col">
                  <Toggle checked={integration.activityEvents} onChange={(v) => { setInteg({ ...integration, activityEvents: v }); reset(); }} label={INTEGRATION_LABEL.activityEvents} hint={INTEGRATION_HINT.activityEvents} />
                  <Toggle checked={integration.statusline} onChange={(v) => { setInteg({ ...integration, statusline: v }); reset(); }} label={INTEGRATION_LABEL.statusline} hint={INTEGRATION_HINT.statusline} />
                  {integration.statusline && (
                    <select value={integration.statuslineMode} onChange={(e) => { setInteg({ ...integration, statuslineMode: e.target.value }); reset(); }}>
                      <option value="wrap">{tr("既存の表示を残す", "Keep the existing status line")}</option>
                      <option value="skip">{tr("既存があれば使わない", "Skip if one exists")}</option>
                    </select>
                  )}
                  <Toggle checked={integration.telemetry} onChange={(v) => { setInteg({ ...integration, telemetry: v }); reset(); }} label={INTEGRATION_LABEL.telemetry} hint={INTEGRATION_HINT.telemetry} />
                  <Toggle checked={allowOtel} onChange={(v) => { setAllowOtel(v); reset(); }} label={tr("計測を yoke へ送る", "Send measurements to yoke")} hint={tr("既存の送り先があっても、このセッションだけ yoke へ送ります", "Sends to yoke for this session only, even if another destination is set")} />
                </div>
              </details>
            )}
          </div>
        </div>
      )}
      {preview && <LaunchPreview p={preview} />}
      {newUnit && (
        <CreateUnit
          projectId={task.projectId}
          defaultGoal={task.objective}
          onClose={() => setNewUnit(false)}
          onCreated={(u) => {
            units.reload();
            setWs(`unit:${u.id}`);
            reset();
          }}
        />
      )}
    </Modal>
  );
}

/** 最初のメッセージを送るか。送れないときは理由と、起動後に渡す方法を出す */
function InitialPromptNotice({ ip }: { ip?: { requested: boolean; send: boolean; chars: number; reason: string | null } }) {
  if (!ip?.requested) return null;
  if (ip.send) return <KV items={[[tr("頼むこと", "Request"), tr(`送る（${ip.chars}文字）`, `Will be sent (${plural(ip.chars, "character")})`)]]} />;
  return <div className="notice notice-amber small">{tr(<>頼むことは送りません：{ip.reason}</>, <>The request won't be sent: {ip.reason}</>)}</div>;
}

function integrationSummary(i: any): string {
  // 一部だけのときは、欄と同じ名前で並べる（仕組みの名前は出さない。DEC-20261213-consistent-terms）
  const on = (["activityEvents", "statusline", "telemetry"] as const).filter((k) => i[k]).map((k) => INTEGRATION_LABEL[k]);
  if (on.length === 3) return tr("オン", "On");
  if (on.length === 0) return tr("オフ", "Off");
  return on.join(tr("／", " / "));
}

/** CLIが未検出のとき：その場で再検出・実行ファイルの指定・別のCLIへの切替。設定画面へ寄り道しても戻れる。 */
function CliSetup({ adapter, other, onDetect, onUseOther, onRegistered, task, onClose }: { adapter: string; other?: any; onDetect: () => Promise<void>; onUseOther: () => void; onRegistered: () => void; task: any; onClose: () => void }) {
  const toast = useUi((s) => s.toast);
  const detour = useUi((s) => s.detour);
  return (
    <div className="notice notice-amber cli-setup" role="alert">
      <div className="cli-setup-title">
        <Icon name="alert" /> {tr(<>{ADAPTER[adapter]} が見つかりません</>, <>{ADAPTER[adapter]} not found</>)}
      </div>
      <div className="row row-wrap" style={{ marginTop: 8 }}>
        <Button size="sm" variant="primary" icon="refresh" onClick={onDetect} busyLabel={tr("検出中…", "Detecting…")}>
          {tr("再検出", "Detect again")}
        </Button>
        <Button
          size="sm"
          icon="file"
          onClick={async () => {
            try {
              const r = await call<any>("agent_register_manual", { adapter });
              if (r?.cancelled) return;
              toast("success", tr(`${ADAPTER[adapter]}を登録しました`, `Registered ${ADAPTER[adapter]}`));
              onRegistered();
            } catch (e) {
              toast("error", errorMessage(e));
            }
          }}
        >
          {tr("場所を指定", "Choose location")}
        </Button>
        {other && (
          <Button size="sm" onClick={onUseOther}>
            {ADAPTER[other.adapter]}
          </Button>
        )}
        <Button
          size="sm"
          variant="ghost"
          icon="settings"
          onClick={() => {
            onClose();
            detour({ screen: "settings", id: "cli" }, { route: { screen: "task", id: task.id }, label: task.title, relaunchTaskId: task.id, adapter });
          }}
        >
          {tr("設定", "Settings")}
        </Button>
        <a className="small" href="#" onClick={(e) => { e.preventDefault(); call("open_external", { url: INSTALL_URL[adapter] }).catch(() => {}); }}>
          {tr("インストール ↗", "Install ↗")}
        </a>
      </div>
    </div>
  );
}

function LaunchPreview({ p }: { p: any }) {
  const integ = p.integration ?? {};
  const warnings: string[] = integ.warnings ?? [];
  const issues = splitIssues(p.profileIssues);
  return (
    <div className="col">
      <KV
        items={[
          ["CLI", tr(`${p.adapter === "codex" ? "Codex" : "Claude Code"}（${p.executable.version ?? "バージョン不明"}）`, `${p.adapter === "codex" ? "Codex" : "Claude Code"} (${p.executable.version ?? "unknown version"})`)],
          [tr("作業フォルダ", "Working folder"), <span className="mono">{p.cwdDisplay}</span>],
          ...(p.unitRepos ? [[tr("リポジトリ", "Repository"), p.unitRepos.map((r: any) => `${r.folder}: ${r.branch}`).join(tr("・", " · "))] as [string, string]] : []),
          [tr("比較基準", "Compared with"), tr(`${p.diffBase.ref ?? "—"} ${p.diffBase.commit ? p.diffBase.commit.slice(0, 10) : ""}（${p.diffBase.note}）`, `${p.diffBase.ref ?? "—"} ${p.diffBase.commit ? p.diffBase.commit.slice(0, 10) : ""} (${p.diffBase.note})`)],
          ...(p.sessionName ? [[tr("名前", "Name"), p.sessionName] as [string, string]] : []),
          [tr("エージェント", "Agent"), p.profileName ?? "—"],
          [tr("モデル", "Model"), p.model ?? tr("CLIの既定", "CLI default")],
          ...(p.permissionMode ? [[tr("権限モード", "Permission mode"), modeLabel(p.permissionMode)] as [string, string]] : []),
          ...(p.effort ? [["effort", String(p.effort)] as [string, string]] : []),
          ...(p.instructionsChars > 0 ? [[tr("役割の指示", "Role instructions"), tr(`${p.instructionsChars}文字`, `${plural(p.instructionsChars, "character")}`)] as [string, string]] : []),
          ...(p.autocompact?.applied ? [[tr("自動で圧縮", "Auto-compact"), `${autocompactLabel(p.autocompact.tokens)}${p.autocompact.source === "agent" ? tr("（エージェント）", " (agent)") : tr("（設定）", " (Settings)")}`] as [string, string]] : []),
          [tr("会話", "Conversation"), p.resume ? tr("再開", "Resumed") : tr("新規", "New")],
        ]}
      />
      <InitialPromptNotice ip={p.initialPrompt} />
      <ContextEstimate c={p.context} />
      {p.knowledge?.length > 0 && (
        <KV items={[[tr("知識", "Knowledge"), knowledgeSummary(p.knowledge)]]} />
      )}
      {/* 管理実行：本文を渡さず、手順で必要になったときに読む資料（DEC-20261226-task-orchestration） */}
      {p.managed?.assets?.length > 0 && <KV items={[[tr("必要なとき読む資料", "Read when needed"), p.managed.assets.map((a: any) => a.title).join(tr("、", ", "))]]} />}
      {p.tools?.length > 0 && <KV items={[[tr("ツール", "Tools"), p.tools.map((t: any) => t.name).join(tr("、", ", "))]]} />}
      {warnings.map((n: string, i: number) => (
        <div key={i} className="notice notice-amber small">
          {n}
        </div>
      ))}
      <PermissionNotes notes={issues.permission} />
      {issues.others.map((i, k) => (
        <div key={k} className={`notice small ${i.severity === "warning" ? "notice-amber" : ""}`}>
          {i.message}
        </div>
      ))}
      <details className="advanced">
        <summary>
          {tr("詳細", "Details")}
        </summary>
        <KV
          items={[
            [tr("実行ファイル", "Executable"), <span className="mono">{p.executable.path}</span>],
            [tr("引数", "Arguments"), <span className="mono">{p.argvPublic.join(" ")}</span>],
          ]}
        />
        <h3 style={{ margin: "10px 0 6px" }}>{tr("連携", "Integration")}</h3>
        <div className="row row-wrap" style={{ marginBottom: 6 }}>
          <Pill tone={(integ.hooksRegistered ?? []).length ? "teal" : "muted"}>{tr(<>hooks {(integ.hooksRegistered ?? []).length}イベント</>, <>hooks: {plural((integ.hooksRegistered ?? []).length, "event")}</>)}</Pill>
          <Pill tone={["wrap", "new"].includes(integ.statuslineMode) ? "teal" : "muted"}>status line: {integ.statuslineMode}</Pill>
          <Pill tone={integ.telemetry === "on" ? "teal" : integ.telemetry === "blocked" ? "amber" : "muted"}>OTel: {integ.telemetry}</Pill>
          {integ.recallAfterCompact && <Pill tone="teal">{tr("圧縮の後に依頼を戻す", "Request restored after compaction")}</Pill>}
        </div>
        {(integ.notes ?? []).map((n: string, i: number) => (
          <div key={i} className="small muted">
            {tr(<>・{n}</>, <>• {n}</>)}
          </div>
        ))}
        <h3 style={{ margin: "10px 0 6px" }}>{tr("能力の解決", "Resolved capabilities")}</h3>
        <ResolvedTable items={p.resolved} />
      </details>
    </div>
  );
}
