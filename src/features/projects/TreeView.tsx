// ファイルのツリー（DEC-20261129-project-files-tab）。プロジェクトの「ファイル」タブと、ワークスペースの右パネルの「ファイル」（DEC-20261221-workspace-files-tab）で使う。
// フォルダの中身は開いたときに読む（file_tree）。名前だけを受け取り、中身は読まない。
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { Icon } from "../../shared/ui";
import { nodeKey, type TreeEntry } from "./fileTree";
import { tr } from "../../shared/i18n";

/** ↑↓で行を移動、→で開く、←で閉じる */
export function moveTreeFocus(e: React.KeyboardEvent<HTMLDivElement>) {
  const rows = [...e.currentTarget.querySelectorAll<HTMLButtonElement>(".tree-row")];
  const i = rows.indexOf(document.activeElement as HTMLButtonElement);
  if (i < 0) return;
  const expanded = rows[i].getAttribute("aria-expanded");
  if (e.key === "ArrowDown" || e.key === "ArrowUp") rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))].focus();
  else if ((e.key === "ArrowRight" && expanded === "false") || (e.key === "ArrowLeft" && expanded === "true")) rows[i].click();
  else return;
  e.preventDefault();
  e.stopPropagation();
}

export interface NodeProps {
  keys: string[];
  version: number;
  shown: { target: string; path: string } | null;
  editorName: string;
  onToggle: (key: string) => void;
  onOpen: (target: string, path: string) => void;
  onEdit: (target: string, path: string) => void;
  onReveal: (target: string, path: string) => void;
}

export function TreeChildren({ target, dir, depth, ...p }: NodeProps & { target: string; dir: string | null; depth: number }) {
  const q = useQuery([], () => call<{ entries: TreeEntry[]; truncated: boolean }>("file_tree", { target, dir }), [target, dir, p.version]);
  const pad = { paddingLeft: depth * 14 + 6 };
  if (q.error)
    return (
      <div className="small dim" style={pad}>
        {q.error.message}
      </div>
    );
  if (!q.data)
    return (
      <div className="small dim" style={pad}>
        {tr("読み込み中…", "Loading…")}
      </div>
    );
  return (
    <div role="group">
      {q.data.entries.map((e) => {
        const key = nodeKey(target, e.path);
        const on = e.dir && p.keys.includes(key);
        const selected = p.shown?.target === target && p.shown.path === e.path;
        const how = !e.inside ? tr("リンク先が作業フォルダの外にあるため開けません", "Can't open: the link points outside the working folder") : e.dir ? e.path : tr(`${e.path}（右に表示）`, `${e.path} (shows on the right)`);
        return (
          <div key={e.path}>
            <div className={`tree-line ${selected ? "on" : ""}`}>
              <button
                className={`tree-row ${e.ignored ? "ignored" : ""}`}
                role="treeitem"
                aria-selected={selected}
                aria-expanded={e.dir && e.inside ? on : undefined}
                aria-label={e.dir ? tr(`${e.name} フォルダ`, `${e.name} folder`) : e.name}
                disabled={!e.inside}
                data-node={key}
                style={pad}
                title={`${how}${e.ignored ? tr("・.gitignoreの対象", " · ignored by .gitignore") : ""}`}
                onClick={() => (e.dir ? p.onToggle(key) : p.onOpen(target, e.path))}
              >
                <span className="tree-mark">{e.dir && e.inside ? (on ? "▾" : "▸") : ""}</span>
                <span className="ellipsis">
                  {e.name}
                  {e.dir ? "/" : ""}
                  {e.link ? " →" : ""}
                </span>
              </button>
              {e.inside && (
                <span className="tree-acts">
                  {!e.dir && (
                    <button className="iconbtn" title={tr(`${p.editorName}で開く`, `Open in ${p.editorName}`)} aria-label={tr(`${e.name} を${p.editorName}で開く`, `Open ${e.name} in ${p.editorName}`)} onClick={() => p.onEdit(target, e.path)}>
                      <Icon name="code" size={12} />
                    </button>
                  )}
                  <button className="iconbtn" title={tr("Finderで表示", "Show in Finder")} aria-label={tr(`${e.name} をFinderで表示`, `Show ${e.name} in Finder`)} onClick={() => p.onReveal(target, e.path)}>
                    <Icon name="external" size={12} />
                  </button>
                </span>
              )}
            </div>
            {on && <TreeChildren target={target} dir={e.path} depth={depth + 1} {...p} />}
          </div>
        );
      })}
      {q.data.entries.length === 0 && (
        <div className="small dim" style={pad}>
          {tr("空のフォルダ", "Empty folder")}
        </div>
      )}
      {q.data.truncated && (
        <div className="small dim" style={pad}>
          {tr("以下省略", "Truncated")}
        </div>
      )}
    </div>
  );
}
