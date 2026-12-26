// ワークスペースで開くエディタ（nvim/vim、DEC-20261127-editor-pane）の表示名。設定「エディタ」と実際に見つかった実行ファイルから決める。
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { tr } from "../../shared/i18n";

/** 実行ファイルのパスや設定値から表示名を作る（例: "/opt/homebrew/bin/nvim" → "nvim"）。決められないときは「エディタ」 */
export function editorLabel(status: { available?: boolean; path?: string; setting?: string } | null | undefined): string {
  const raw = (status?.available ? status.path : status?.setting) ?? "";
  const base = raw.trim().split("/").filter(Boolean).pop() ?? "";
  return base || tr("エディタ", "Editor");
}

/** 設定を保存すると ["settings"] の再取得で表示も変わる */
export function useEditorLabel(): string {
  const q = useQuery(["settings"], () => call<any>("editor_status"), []);
  return editorLabel(q.data);
}
