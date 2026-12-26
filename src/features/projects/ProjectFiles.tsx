// プロジェクトの「ファイル」タブ（DEC-20261129-project-files-tab）：設定されている場所（基準フォルダ・リポジトリ・CLIの指示や設定）と、その中のツリー。
// ファイルは右に表示する（DEC-20261129-view-text-files。読み取り専用）。編集は行のボタンから「エディタ」タブ（DEC-20261129-project-page-editor）で。フォルダの中身は開いたときに読む。
import { useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { useQuery } from "../../shared/api/useQuery";
import { useViewState } from "../../shared/drafts";
import { ADAPTER } from "../../shared/format";
import { Button, Card, Empty, ErrorBox, Icon, Loading, Pill } from "../../shared/ui";
import { FileView } from "../viewer/FileView";
import { baseName } from "../viewer/model";
import { editInProject, openFileView } from "../workspace/actions";
import { useEditorLabel } from "../workspace/editorName";
import { keysToReveal, nodeKey, rootTitle, toggleKey, type PlaceFile, type PlaceRoot } from "./fileTree";
import { moveTreeFocus, TreeChildren, type NodeProps } from "./TreeView";
import { tr } from "../../shared/i18n";

interface Shown {
  target: string;
  path: string;
  back?: string[];
  line?: number;
}

export function ProjectFiles({ projectId }: { projectId: string }) {
  const toast = useUi((s) => s.toast);
  const editorName = useEditorLabel();
  const q = useQuery(["projects"], () => call<{ roots: PlaceRoot[] }>("project_places", { id: projectId }), [projectId]);
  // 画面を移動して戻っても、開いていた場所を保つ（アプリの実行中だけ）
  const [open, setOpen] = useViewState<string[] | null>(`project.${projectId}.files.open`, null);
  const [shown, setShown] = useViewState<Shown | null>(`project.${projectId}.files.shown`, null);
  const [version, setVersion] = useState(0);
  if (q.error) return <ErrorBox error={q.error} onRetry={q.reload} />;
  if (!q.data) return <Loading />;
  const roots = q.data.roots;
  if (roots.length === 0) return <Empty title={tr("フォルダなし", "Folder missing")} />;
  // 場所が1つならはじめから開いておく
  const keys = open ?? (roots.length === 1 ? [nodeKey(roots[0].target, "")] : []);
  const openFile = (target: string, path: string) => setShown({ target, path });
  const openPlace = (r: PlaceRoot, f: PlaceFile) => {
    if (!f.dir) return openFile(r.target, f.path);
    setOpen([...new Set([...keys, ...keysToReveal(r, f.path)])]);
    // ツリーの読み込みを待って見える位置へ
    setTimeout(() => document.querySelector(`[data-node="${CSS.escape(nodeKey(r.target, f.path))}"]`)?.scrollIntoView({ block: "nearest" }), 300);
  };
  const reveal = (target: string, path: string) => call("open_in_app", { target, app: null, kind: "finder", path: path || null }).catch((e) => toast("error", errorMessage(e)));
  // 表示中のものが、場所の変更（リポジトリを外した等）で対象でなくなったら出さない
  const current = shown && roots.some((r) => r.target === shown.target && r.exists) ? shown : null;
  return (
    <>
      <Card
        title={tr("場所", "Location")}
        actions={
          <Button
            size="sm"
            icon="refresh"
            title={tr("更新", "Refresh")}
            onClick={() => {
              q.reload();
              setVersion((v) => v + 1);
            }}
          />
        }
      >
        <div className="place-list">
          {roots.map((r) => (
            <div key={r.target} className="place">
              <div className="row small">
                <b>{rootTitle(r)}</b>
                {!r.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
                <span className="mono dim ellipsis grow" title={r.displayPath}>
                  {r.displayPath}
                </span>
              </div>
              {r.exists && (
                <div className="place-files">
                  {r.files.map((f) => (
                    <button
                      key={f.path}
                      className="place-file mono"
                      disabled={!f.inside}
                      title={!f.inside ? tr("リンク先が作業フォルダの外にあるため開けません", "Can't open: the link points outside the working folder") : tr(`${ADAPTER[f.adapter] ?? f.adapter}の${f.label}${f.dir ? "（下のツリーで開く）" : ""}`, `${ADAPTER[f.adapter] ?? f.adapter} ${f.label}${f.dir ? " (opens in the tree below)" : ""}`)}
                      onClick={() => openPlace(r, f)}
                    >
                      {relName(r, f)}
                      <span className="dim">{f.label}</span>
                    </button>
                  ))}
                </div>
              )}
            </div>
          ))}
        </div>
      </Card>
      <div className={`project-files ${current ? "with-view" : ""}`}>
        <div className="tree" data-nav-scope role="tree" aria-label={tr("ファイル", "Files")} onKeyDown={moveTreeFocus}>
          {roots.map((r) => (
            <Root key={r.target} root={r} keys={keys} version={version} shown={current} editorName={editorName} onToggle={(k) => setOpen(toggleKey(keys, k))} onOpen={openFile} onEdit={(t, path) => void editInProject(projectId, t, path)} onReveal={reveal} />
          ))}
        </div>
        {current && (
          <div className="run-pane project-file-view">
            <div className="row small project-file-head">
              <b className="ellipsis grow">{baseName(current.path)}</b>
              <Button size="sm" variant="ghost" icon="split-row" title={tr("ワークスペースで開く", "Open in workspace")} onClick={() => openFileView(current.target, current.path)} />
              <button className="iconbtn" aria-label={tr("表示を閉じる", "Close the view")} onClick={() => setShown(null)}>
                <Icon name="close" size={13} />
              </button>
            </div>
            <FileView key={nodeKey(current.target, current.path)} target={current.target} path={current.path} back={current.back ?? []} line={current.line} openLines onEdit={(path) => void editInProject(projectId, current.target, path)} onOpen={(path, back, line) => setShown({ target: current.target, path, back, line })} />
          </div>
        )}
      </div>
    </>
  );
}

/** 場所のフォルダから見た名前（起点がリポジトリ直下のときの前置きを省く） */
function relName(r: PlaceRoot, f: PlaceFile): string {
  return r.start && f.path.startsWith(`${r.start}/`) ? f.path.slice(r.start.length + 1) : f.path;
}

function Root({ root, ...p }: NodeProps & { root: PlaceRoot }) {
  const key = nodeKey(root.target, "");
  const on = p.keys.includes(key);
  return (
    <div>
      <button className="tree-row tree-root" role="treeitem" aria-expanded={root.exists ? on : undefined} disabled={!root.exists} data-node={key} title={root.displayPath} onClick={() => p.onToggle(key)}>
        <span className="tree-mark">{on ? "▾" : "▸"}</span>
        <b className="ellipsis">{rootTitle(root)}</b>
        {!root.exists && <Pill tone="red">{tr("フォルダなし", "Folder missing")}</Pill>}
      </button>
      {on && root.exists && <TreeChildren target={root.target} dir={null} depth={1} {...p} />}
    </div>
  );
}
