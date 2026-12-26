// どこからでも yoke を呼ぶキーの登録（DEC-20261201-global-hotkey）。押した組み合わせをそのまま登録する。Esc でやめる。
import { useEffect, useRef, useState } from "react";
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { Button, Hint, Icon } from "../../shared/ui";
import { accelerator, hotkeyLabel } from "../../shared/hotkey";
import { tr } from "../../shared/i18n";
import { useHotkeyCapture } from "../workspace/hotkey";

export function HotkeyField({ value, onSave }: { value: string; onSave: (v: string) => Promise<boolean> }) {
  const [capturing, setCapturing] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  const status = useQuery<{ registered: string | null; error: string | null }>(["settings"], () => call("hotkey_status"), []);
  const save = useRef(onSave);
  save.current = onSave;
  useEffect(() => {
    if (!capturing) return;
    useHotkeyCapture.setState({ capturing: true });
    const key = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      // ほかのショートカット（⌘K など）を動かさない
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.code === "Escape" && !e.metaKey && !e.ctrlKey && !e.altKey) return setCapturing(false);
      const a = accelerator(e);
      if (!a) return;
      setCapturing(false);
      void save.current(a);
    };
    const away = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) setCapturing(false);
    };
    const blur = () => setCapturing(false);
    window.addEventListener("keydown", key, true);
    window.addEventListener("mousedown", away);
    window.addEventListener("blur", blur);
    return () => {
      useHotkeyCapture.setState({ capturing: false });
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("mousedown", away);
      window.removeEventListener("blur", blur);
    };
  }, [capturing]);
  const error = status.data?.error;
  return (
    <div className="field" style={{ marginTop: 10 }}>
      <span className="field-label">
        <Hint text={tr("どのアプリからでも使えます。対応待ちがあれば移り、なければ表示／非表示を切り替えます。ほかのアプリではこのキーが使えなくなります", "Works in any app. Goes to what needs attention, or shows/hides yoke if nothing does. Other apps no longer receive this key")}>{tr("yoke を呼ぶキー", "Key to call yoke")}</Hint>
      </span>
      <span className="row" ref={box}>
        <Button size="sm" variant={capturing ? "primary" : "secondary"} onClick={() => setCapturing(!capturing)} title={tr("押した組み合わせを登録（Escでやめる）", "Registers the keys you press (Esc to cancel)")}>
          {capturing ? tr("キーを押す", "Press keys") : hotkeyLabel(value) || tr("未設定", "Not set")}
        </Button>
        {value && !capturing && (
          <button className="iconbtn" title={tr("外す", "Clear")} aria-label={tr("外す", "Clear")} onClick={() => void save.current("")}>
            <Icon name="close" size={12} />
          </button>
        )}
      </span>
      {error && <span className="field-hint amber">{error}</span>}
    </div>
  );
}
