// 表示できるファイルを、作業フォルダから探して開く（DEC-20261129-file-viewers）。新しいものから並べ、あいまい一致で絞り込む。
import { useMemo, useState } from "react";
import { create } from "zustand";
import { call } from "../../shared/ipc";
import { fuzzyMatch } from "../../shared/keymap";
import { isImeComposing } from "../../shared/ime";
import { useQuery } from "../../shared/useQuery";
import { ErrorBox, Loading, Modal } from "../../shared/ui";
import { openFileView } from "../workspace/actions";
import { KIND_LABEL, type FileKind } from "./model";
import { tr } from "../../shared/i18n";

const usePicker = create<{ target: string | null; set: (t: string | null) => void }>((set) => ({ target: null, set: (target) => set({ target }) }));

export function openFilePicker(target: string) {
  usePicker.getState().set(target);
}

/** App に1つだけ置く。 */
export function FilePickerHost() {
  const target = usePicker((s) => s.target);
  return target ? <FilePicker key={target} target={target} onClose={() => usePicker.getState().set(null)} /> : null;
}

function FilePicker({ target, onClose }: { target: string; onClose: () => void }) {
  const q = useQuery([], () => call<{ files: { target: string; place: string | null; path: string; kind: FileKind }[]; truncated: boolean }>("file_view_list", { target }), [target]);
  const [text, setText] = useState("");
  const [idx, setIdx] = useState(0);
  const found = useMemo(() => {
    const files = q.data?.files ?? [];
    const s = text.trim();
    if (!s) return files;
    return files
      .map((f) => ({ f, m: fuzzyMatch(s, f.place ? `${f.place}/${f.path}` : f.path) }))
      .filter((x) => x.m)
      .sort((a, b) => b.m!.score - a.m!.score)
      .map((x) => x.f);
  }, [q.data, text]);
  const shown = found.slice(0, 100);
  const at = Math.min(idx, Math.max(0, shown.length - 1));
  const open = (f: { target: string; path: string }) => {
    onClose();
    openFileView(f.target, f.path);
  };
  return (
    <Modal title={tr("ファイル", "Files")} onClose={onClose}>
      <div className="file-picker">
        <input
          autoFocus
          className="picker-search"
          value={text}
          placeholder={tr("検索", "Search")}
          aria-label={tr("ファイル名で絞り込む", "Filter by file name")}
          onChange={(e) => {
            setText(e.target.value);
            setIdx(0);
          }}
          onKeyDown={(e) => {
            if (isImeComposing(e.nativeEvent)) return;
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const n = Math.max(0, Math.min(shown.length - 1, at + (e.key === "ArrowDown" ? 1 : -1)));
              setIdx(n);
              document.getElementById(`file-pick-${n}`)?.scrollIntoView({ block: "nearest" });
            } else if (e.key === "Enter" && shown[at]) open(shown[at]);
          }}
        />
        {q.error && <ErrorBox error={q.error} onRetry={q.reload} />}
        {!q.data && !q.error && <Loading />}
        <div className="file-picker-list">
          {shown.map((f, i) => (
            <button key={`${f.target}:${f.path}`} id={`file-pick-${i}`} className={`picker-item ${i === at ? "on" : ""}`} title={f.path} onMouseMove={() => setIdx(i)} onClick={() => open(f)}>
              <span className="picker-main">
                <span className="ellipsis mono">
                  {f.place && <span className="dim">{f.place} › </span>}
                  {f.path}
                </span>
              </span>
              <span className="dim small">{KIND_LABEL[f.kind]}</span>
            </button>
          ))}
        </div>
        {q.data && shown.length === 0 && <div className="dim small">{tr("なし", "None")}</div>}
        {q.data && (found.length > shown.length || q.data.truncated) && (
          <div className="dim small">
            {found.length > shown.length ? `${shown.length} / ${found.length.toLocaleString()}` : ""}
            {q.data.truncated ? tr("（新しい20,000件）", " (newest 20,000)") : ""}
          </div>
        )}
      </div>
    </Modal>
  );
}
