// プロジェクトの「エディタ」タブ（DEC-20261129-project-page-editor）：基準フォルダ・リポジトリを、ユーザーのエディタ（nvim/vim）でページの中に開く。
// 動いているエディタは本体の一覧（shell_list）から探す。画面を移っても動き続け、戻ると続きから使える。
// ワークスペースのペインにあるものも、ここで表示できる（端末のDOMは1つ。2つの画面は同時に出ない）。
import { useEffect, useRef, useState } from "react";
import { call } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { useViewState } from "../../shared/drafts";
import { useQuery, type QueryState } from "../../shared/api/useQuery";
import { askTerminate } from "../../shared/confirm";
import { Button, Empty, ErrorBox, Loading, StatusDot } from "../../shared/ui";
import { TerminalView } from "../terminal/TerminalView";
import { discardShell, requestCloseShell, startProjectEditor } from "../workspace/actions";
import { CloseConfirmHost } from "../workspace/CloseConfirm";
import { useEditorLabel } from "../workspace/editorName";
import * as L from "../workspace/layout";
import { useWorkspace, wsApply } from "../workspace/store";
import type { PlaceRoot } from "./fileTree";
import { currentPlace, editorAt, editorPlaces, endedCleanly, isProjectEditor, type EditorInfo } from "./editorPlaces";
import { tr } from "../../shared/i18n";

/** 未保存の数などを更新する間隔 */
const POLL_MS = 3000;

interface Props {
  projectId: string;
  shells: QueryState<EditorInfo[]>;
  /** タブを押して開いた（動いていなければ起動する）。画面を戻っただけ・yoke-cli で開いただけでは起動しない */
  autoStart: boolean;
  onStarted: () => void;
}

export function ProjectEditor({ projectId, shells, autoStart, onStarted }: Props) {
  const toast = useUi((s) => s.toast);
  const name = useEditorLabel();
  const places = useQuery(["projects"], () => call<{ roots: PlaceRoot[] }>("project_places", { id: projectId }), [projectId]);
  const [picked, setPicked] = useViewState<string | null>(`project.${projectId}.editor.target`, null);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const ws = useWorkspace((s) => s.ws);
  const list = shells.data ?? [];
  const options = editorPlaces(places.data?.roots ?? [], list, projectId);
  const place = currentPlace(options, list, projectId, picked);
  const editor = place ? editorAt(list, projectId, place.target) : null;
  const loc = editor ? L.locateShell(ws, editor.id) : null;
  const ready = !!places.data && !!shells.data;

  const start = async (target: string) => {
    if (starting) return;
    setStarting(true);
    setError(null);
    try {
      if (editor && !editor.live) discardShell(editor.id);
      await startProjectEditor(target);
      setPicked(target);
      shells.reload();
    } catch (e) {
      setError(e);
    } finally {
      setStarting(false);
    }
  };

  const asked = useRef(false);
  useEffect(() => {
    if (!autoStart || !ready || asked.current) return;
    asked.current = true;
    onStarted();
    if (place && !editor?.live) void start(place.target);
  }, [autoStart, ready]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!autoStart) asked.current = false;
  }, [autoStart]);

  useEffect(() => {
    const t = setInterval(() => document.visibilityState === "visible" && shells.reload(), POLL_MS);
    return () => clearInterval(t);
  }, [shells.reload]); // eslint-disable-line react-hooks/exhaustive-deps

  // :q などで終えたものは片付ける（ワークスペースにあればペインごと）
  const done = list.filter((s) => isProjectEditor(s, projectId) && endedCleanly(s)).map((s) => s.id);
  useEffect(() => {
    done.forEach(discardShell);
  }, [done.join(",")]); // eslint-disable-line react-hooks/exhaustive-deps

  if (places.error) return <ErrorBox error={places.error} onRetry={places.reload} />;
  if (shells.error) return <ErrorBox error={shells.error} onRetry={shells.reload} />;
  if (!ready) return <Loading />;
  if (!place) return <Empty title={tr("フォルダなし", "Folder missing")} />;

  const toWorkspace = () => {
    if (!editor) return;
    wsApply((w) => (loc ? L.focusPane(w, loc.tabId, loc.paneId) : L.openShell(w, { id: editor.id, target: editor.target, label: editor.label, tool: "editor" }, "tab")));
  };
  const shown = editor && !endedCleanly(editor) ? editor : null;
  return (
    <div className="project-editor">
      <div className="row small project-editor-head">
        {options.length > 1 ? (
          <select aria-label={tr("エディタで開く場所", "Where to open in the editor")} value={place.target} onChange={(e) => setPicked(e.target.value)}>
            {options.map((o) => (
              <option key={o.target} value={o.target}>
                {o.title}
                {editorAt(list, projectId, o.target)?.live ? " ●" : ""}
              </option>
            ))}
          </select>
        ) : (
          <b className="ellipsis">{place.title}</b>
        )}
        <span className="mono dim ellipsis grow" title={place.path}>
          {place.path}
        </span>
        {shown?.live && (
          <>
            <span className="project-editor-state">
              <StatusDot tone={shown.busy ? "amber" : "teal"} /> {(shown.unsaved ?? 0) > 0 ? tr(`未保存 ${shown.unsaved}件`, `${shown.unsaved} unsaved`) : shown.unsaved === 0 ? tr("保存済み", "Saved") : (shown.editor ?? tr("動作中", "Running"))}
            </span>
            <Button size="sm" variant="ghost" icon="split-row" title={loc ? tr("ワークスペースのペインへ移る", "Go to its workspace pane") : tr("ワークスペースで、セッションやシェルと並べて使う", "Use it in the workspace, side by side with sessions and shells")} onClick={toWorkspace} />
            <Button size="sm" variant="danger" title={tr("エディタを終了する（未保存があれば確認します）", "Quit the editor (asks if there are unsaved changes)")} onClick={() => requestCloseShell(shown.id).catch((e) => toast("error", String(e?.message ?? e)))}>
              {tr("終了", "Quit")}
            </Button>
          </>
        )}
      </div>
      {error !== null && <ErrorBox error={error} />}
      {shown && !shown.live && (
        <div className="ended-bar">
          <span className="grow">
            {tr("終了", "Exited")}
            {shown.exit?.exitCode != null ? tr(`（終了コード ${shown.exit.exitCode}）`, ` (exit code ${shown.exit.exitCode})`) : shown.exit?.signal ? tr(`（${shown.exit.signal}）`, ` (${shown.exit.signal})`) : ""}
          </span>
          {(shown.exit?.leftover ?? 0) > 0 && (
            <Button size="sm" variant="danger" onClick={async () => { if (await askTerminate()) await call("shell_terminate_leftovers", { id: shown.id }).catch((e) => toast("error", String(e?.message ?? e))); }}>
              {tr(<>残り {shown.exit!.leftover} を終了</>, <>Terminate {shown.exit!.leftover} remaining</>)}
            </Button>
          )}
          <Button size="sm" variant="primary" icon="refresh" disabled={starting || (shown.exit?.leftover ?? 0) > 0} onClick={() => start(place.target)} title={tr("開き直す", "Reopen")} />
        </div>
      )}
      {shown ? (
        <div className="project-editor-term">
          <TerminalView key={shown.id} runId={shown.id} live={shown.live} autoFocus findable={false} />
        </div>
      ) : starting ? (
        <Loading label={tr(`${name}を起動しています`, `Starting ${name}`)} />
      ) : (
        <Empty
          title={name}
          action={
            <Button variant="primary" icon="code" onClick={() => start(place.target)}>
              {tr("開く", "Open")}
            </Button>
          }
        />
      )}
      <CloseConfirmHost />
    </div>
  );
}
