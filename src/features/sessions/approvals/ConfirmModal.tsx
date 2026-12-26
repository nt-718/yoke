// 確認ダイアログ（Git の操作・本線で試す・変更の破棄）。
import { tr } from "../../../shared/i18n";
import { Button, Modal } from "../../../shared/ui";

export interface Confirm {
  title: string;
  message: string;
  label: string;
  danger?: boolean;
  run: () => void;
}

export function ConfirmModal({ c, onClose }: { c: Confirm; onClose: () => void }) {
  return (
    <Modal
      title={c.title}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{tr("キャンセル", "Cancel")}</Button>
          <Button
            variant={c.danger ? "danger" : "primary"}
            onClick={() => {
              onClose();
              c.run();
            }}
          >
            {c.label}
          </Button>
        </>
      }
    >
      <p className="small" style={{ whiteSpace: "pre-wrap" }}>
        {c.message}
      </p>
    </Modal>
  );
}
