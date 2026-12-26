import { tr } from "../../shared/i18n";
import { Button } from "../../shared/ui";

/** 見出しの右端は「登録」「作成」の順。タブ固有の操作はその前に置く。 */
export function LibraryActions({ registerTitle, onRegister, onCreate, drafting }: {
  registerTitle: string;
  onRegister: () => void | Promise<void>;
  onCreate?: () => void;
  drafting?: boolean;
}) {
  return (
    <>
      <Button title={registerTitle} onClick={onRegister}>{tr("登録", "Register")}</Button>
      {onCreate && (
        <Button variant="primary" onClick={onCreate}>
          {drafting ? tr("作成中", "Draft") : tr("作成", "Create")}
        </Button>
      )}
    </>
  );
}
