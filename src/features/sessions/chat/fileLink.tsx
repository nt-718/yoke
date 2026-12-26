// チャット・文書の中のファイル参照（`src/a.ts:12` など）をクリックで開く（DEC-20261127-open-chat-file-refs／DEC-20261129-file-viewers）。
import { useMemo, useRef, useState, type ReactNode } from "react";
import { call, errorMessage } from "../../../shared/api/ipc";
import { useUi } from "../../../app/navigation/store";
import { Modal, type CodeLink } from "../../../shared/ui";
import { openFileInEditor, openFileView } from "../../workspace/actions";
import { useEditorLabel } from "../../workspace/editorName";
import { resolveRelative } from "../../viewer/model";
import { makeExistsChecker, opensInViewer, parseFileRef, type FileRef } from "./fileRef";
import { tr } from "../../../shared/i18n";

type Candidate = { path: string; display: string };
type How = "default" | "editor" | "tab";

/**
 * yoke側で作業フォルダ内の実在するファイルに解決して開く。
 * クリックは、Markdown・CSV・PDF・画像ならファイル表示（行の指定があればエディタ）、それ以外はエディタ（nvim/vim）の該当行。
 * ⌥クリックは常にエディタ、⌘クリックは新しいタブでファイル表示。候補が複数なら選ばせる。
 * 作業フォルダに見つからない参照はリンクにしない（DEC-20261128-link-only-existing-files）。
 * doc を渡すと、その文書からの相対パスを先に試し、doc.open で同じ場所に開く（種類を問わない。DEC-20261129-view-text-files）。
 * 行の指定があるものは、doc.lines のときだけ同じ場所で開く（ほかは今までどおりエディタの該当行）。
 */
export function useFileLink(target: string, doc?: { path: string; open: (path: string, line?: number) => void; lines?: boolean }): { link: CodeLink; chooser: ReactNode } {
  const toast = useUi((s) => s.toast);
  const editorName = useEditorLabel();
  const [choose, setChoose] = useState<{ ref: FileRef; how: How; candidates: Candidate[] } | null>(null);
  const docPath = doc?.path;
  // 開く先は最新のものを使う（link を作り直さない）
  const openDoc = useRef(doc?.open);
  openDoc.current = doc?.open;
  const docLines = useRef(false);
  docLines.current = !!doc?.lines;
  const openPath = (path: string, ref: FileRef, how: How) => {
    if (how === "tab") openFileView(target, path, { newTab: true });
    else if (how === "default" && openDoc.current && (ref.line === null || docLines.current)) openDoc.current(path, ref.line ?? undefined);
    else if (how === "default" && opensInViewer(path, ref.line)) (openDoc.current ?? ((p: string) => openFileView(target, p)))(path);
    else void openFileInEditor(target, path, ref.line ?? undefined);
  };
  const exists = useMemo(() => makeExistsChecker((paths) => call<boolean[]>("file_ref_exists", { target, references: paths })), [target]);
  /** 試す順のパス。文書の中では、その文書からの相対が先 */
  const pathsOf = (ref: FileRef): string[] => {
    const rel = docPath ? resolveRelative(docPath, ref.path) : null;
    return rel && rel !== ref.path ? [rel, ref.path] : [ref.path];
  };
  const link = useMemo<CodeLink>(
    () => ({
      test: (text) => parseFileRef(text) !== null,
      check: async (text) => {
        const ref = parseFileRef(text);
        if (!ref) return false;
        for (const p of pathsOf(ref)) if (await exists(p)) return true;
        return false;
      },
      missingTitle: tr("作業フォルダにないファイル", "File not in the working folder"),
      title: tr(`クリックで開く・⌥クリックで${editorName}・⌘クリックで新しいタブ`, `Click to open, ⌥-click for ${editorName}, ⌘-click to open in a new tab`),
      open: async (text, e) => {
        const ref = parseFileRef(text);
        if (!ref) return;
        const how: How = e.metaKey ? "tab" : e.altKey ? "editor" : "default";
        try {
          for (const p of pathsOf(ref)) {
            const { candidates } = await call<{ candidates: Candidate[] }>("file_ref_resolve", { target, reference: p });
            if (candidates.length === 0) continue;
            if (candidates.length === 1) openPath(candidates[0].path, ref, how);
            else setChoose({ ref, how, candidates });
            return;
          }
          toast("info", tr(`作業フォルダ内に見つかりません: ${ref.path}（別のブランチ・フォルダのファイルかもしれません）`, `Not found in the working folder: ${ref.path} (it may belong to another branch or folder)`));
        } catch (err) {
          toast("error", errorMessage(err));
        }
      },
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [target, editorName, exists, docPath],
  );
  const chooser = choose && (
    <Modal title={tr(`${choose.ref.path} の候補（${choose.candidates.length}件）`, `Matches for ${choose.ref.path} (${choose.candidates.length})`)} onClose={() => setChoose(null)}>
      <div className="col file-ref-choices">
        {choose.candidates.map((c) => (
          <button
            key={c.path}
            className="menu-item mono"
            onClick={() => {
              setChoose(null);
              openPath(c.path, choose.ref, choose.how);
            }}
          >
            {c.display}
            {choose.ref.line ? `:${choose.ref.line}` : ""}
          </button>
        ))}
      </div>
    </Modal>
  );
  // link は同じ参照を保つ（Markdownの部品を作り直さないため）
  return { link, chooser };
}
