// 右パネルの中身（DEC-20261221-workspace-files-tab）：「変更」（一覧と Git の操作。DEC-20261205-right-panel-and-changes-pane）と「ファイル」（作業フォルダのツリー）を切り替える。
// ファイルを押すと会話の右（ファイルのペイン）に開き、フォーカスは元のセッション・シェルのまま（右パネルを消さない）。
import { useState, type ReactNode } from "react";
import { call } from "../../shared/api/ipc";
import { toastError } from "../../shared/notify";
import { useViewState } from "../../shared/drafts";
import { Icon, Tabs } from "../../shared/ui";
import { tr } from "../../shared/i18n";
import { moveTreeFocus, TreeChildren } from "../projects/TreeView";
import { toggleKey } from "../projects/fileTree";
import { useEditorLabel } from "./editorName";
import { openEditorFor, openFileView } from "./actions";
import * as L from "./layout";
import { useWorkspace, wsApply, type SideTab } from "./store";

export function SideBody({ target, children }: { target: string; /** 「変更」で見せるもの */ children: ReactNode }) {
  const tab = useWorkspace((s) => s.sideTab);
  const setTab = useWorkspace((s) => s.setSideTab);
  const [version, setVersion] = useState(0);
  return (
    <>
      <div className="side-tabs">
        <Tabs<SideTab>
          tabs={[
            { id: "changes", label: tr("変更", "Changes") },
            { id: "files", label: tr("ファイル", "Files") },
          ]}
          value={tab}
          onChange={setTab}
        />
        {tab === "files" && (
          <button className="iconbtn" title={tr("更新", "Refresh")} aria-label={tr("ファイルの一覧を更新", "Refresh the file list")} onClick={() => setVersion((v) => v + 1)}>
            <Icon name="refresh" size={13} />
          </button>
        )}
      </div>
      {tab === "changes" ? children : <SideFiles key={target} target={target} version={version} />}
    </>
  );
}

function SideFiles({ target, version }: { target: string; version: number }) {
  const editorName = useEditorLabel();
  // 開いているフォルダは作業フォルダごとに保つ（アプリの実行中だけ）
  const [open, setOpen] = useViewState<string[]>(`side.files.${target}.open`, []);
  // 今のタブで表示中のファイル（ツリーで印を付ける）
  const shown = useWorkspace((s) => {
    const t = L.activeTab(s.ws);
    const v = t ? L.panesOf(t.root).find((p) => p.view?.type === "file" && p.view.target === target)?.view : undefined;
    return v?.type === "file" ? v.path : null;
  });
  const openFile = (t: string, path: string) => {
    const tab = L.activeTab(useWorkspace.getState().ws);
    const from = tab ? { tabId: tab.id, paneId: tab.focus } : null;
    openFileView(t, path);
    if (from) wsApply((ws) => L.refocusAfterOpen(ws, from));
  };
  const reveal = (t: string, path: string) => call("open_in_app", { target: t, app: null, kind: "finder", path: path || null }).catch(toastError);
  return (
    <div className="tree side-tree" data-nav-scope role="tree" aria-label={tr("ファイル", "Files")} onKeyDown={moveTreeFocus}>
      <TreeChildren
        target={target}
        dir={null}
        depth={0}
        keys={open}
        version={version}
        shown={shown ? { target, path: shown } : null}
        editorName={editorName}
        onToggle={(k) => setOpen(toggleKey(open, k))}
        onOpen={openFile}
        onEdit={(t, path) => void openEditorFor(t, "row", undefined, path)}
        onReveal={reveal}
      />
    </div>
  );
}
