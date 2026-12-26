import { useUi } from "../navigation/store";
import { keyHelp } from "../../shared/keymap";
import { tr } from "../../shared/i18n";
import { Modal, Pill } from "../../shared/ui";

/** キー一覧（?）。 */
export function KeyHelp({ onClose }: { onClose: () => void }) {
  const vimKeys = useUi((s) => s.vimKeys);
  return (
    <Modal title={tr("キー一覧", "Keyboard shortcuts")} onClose={onClose} wide>
      {!vimKeys && <Pill>{tr("vim キー：オフ", "vim keys: off")}</Pill>}
      <div className="keyhelp">
        {keyHelp().map((g) => (
          <section key={g.group} className="keyhelp-group">
            <h3>{g.group}</h3>
            <table className="keys">
              <tbody>
                {g.items.map((it) => (
                  <tr key={it.keys}>
                    <td className="keyhelp-keys">
                      <kbd>{it.keys}</kbd>
                    </td>
                    <td>{it.label}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        ))}
      </div>
    </Modal>
  );
}
