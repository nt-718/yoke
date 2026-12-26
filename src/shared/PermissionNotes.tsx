// 権限に関わる追加の引数の注意（DEC-20261129-confirm-agent-rule-changes）。確認・起動・エージェントの画面で同じ見た目にする。
import { tr } from "./i18n";

export interface PermissionNote {
  severity: string;
  message: string;
  category?: string;
}

/** エージェントの注意のうち、権限に関わるものとそれ以外を分ける（起動できないerrorは除く） */
export function splitIssues(issues: PermissionNote[] | null | undefined): { permission: PermissionNote[]; others: PermissionNote[] } {
  const shown = (issues ?? []).filter((i) => i.severity !== "error");
  return { permission: shown.filter((i) => i.category === "permission"), others: shown.filter((i) => i.category !== "permission") };
}

export function PermissionNotes({ notes }: { notes: PermissionNote[] }) {
  const loosens = notes.filter((n) => n.severity === "warning");
  const grants = notes.filter((n) => n.severity !== "warning");
  return (
    <>
      {loosens.length > 0 && (
        <div className="notice notice-red" role="alert">
          <strong>{tr("権限の確認を緩めます", "Loosens permission checks")}</strong>
          <ul>
            {loosens.map((n, i) => (
              <li key={i}>{n.message}</li>
            ))}
          </ul>
        </div>
      )}
      {grants.length > 0 && (
        <div className="notice notice-amber small">
          {tr("追加の許可", "Additional permissions")}
          <ul>
            {grants.map((n, i) => (
              <li key={i}>{n.message}</li>
            ))}
          </ul>
        </div>
      )}
    </>
  );
}
