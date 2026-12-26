// チャットの入力欄の下：モデル・effort・権限モードの切り替え（Claude Codeのみ。DEC-20261202-switch-model-and-mode・DEC-20261218-reasoning-effort）。
// 出すかどうかは session_mode_get の能力（modelSwitch・supported）で決める（DEC-20261212-model-picker-when-switchable）。
// まだ分からないモデル・権限モードは出さない（「不明」や項目名だけを並べない。DEC-20261223-hide-unknown-input-values）。
import { useEffect, useState } from "react";
import { call, errorMessage, onDomainChanged } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { tr } from "../../shared/i18n";
import { MODEL_ALIASES } from "../assistant/context";
import { EFFORT_LEVELS, blockedMessage, canSwitchModel, effortCommand, effortLabel, modeLabel, modelCommand, showsMode, type ModeInfo } from "./switchModes";

/** このアプリで送った effort（run ごと）。CLI の今の値は読めないため、送ったものを「送った値」として出す（DEC-20261218-reasoning-effort） */
const sentEffort = new Map<string, string>();

export function SessionControls({ runId, modelLabel, disabled }: { runId: string; modelLabel: string | null; disabled: boolean }) {
  const toast = useUi((s) => s.toast);
  const [info, setInfo] = useState<ModeInfo | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let stopped = false;
    const load = () =>
      call<ModeInfo>("session_mode_get", { runId })
        .then((r) => !stopped && setInfo(r))
        .catch(() => !stopped && setInfo(null));
    setInfo(null);
    void load();
    const off = onDomainChanged((entity, id) => {
      if (entity === "sessionMode" && id === runId) void load();
    });
    // 端末でモードを変えたときも追従する（会話ログを読むだけで軽い）
    const timer = window.setInterval(() => void load(), 3000);
    return () => {
      stopped = true;
      off();
      window.clearInterval(timer);
    };
  }, [runId]);

  const switchModel = async (alias: string) => {
    const cmd = modelCommand(alias);
    if (!cmd) return;
    setBusy(true);
    try {
      await call("session_send_prompt", { runId, text: cmd, attachments: [] });
      toast("info", tr(`${alias} への切り替えを送りました（反映は表示のモデル名で確認できます）`, `Sent the switch to ${alias} (check the model name shown here)`));
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const [effort, setEffort] = useState<string | null>(() => sentEffort.get(runId) ?? null);
  useEffect(() => setEffort(sentEffort.get(runId) ?? null), [runId]);
  const switchEffort = async (level: string) => {
    const cmd = effortCommand(level);
    if (!cmd) return;
    setBusy(true);
    try {
      await call("session_send_prompt", { runId, text: cmd, attachments: [] });
      sentEffort.set(runId, level);
      setEffort(level);
      toast("info", tr(`effort を ${level} にする指示を送りました`, `Sent the switch to effort ${level}`));
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const switchMode = async (mode: string) => {
    setBusy(true);
    try {
      await call("session_mode_set", { runId, mode });
      setInfo(await call<ModeInfo>("session_mode_get", { runId }));
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const why = info && showsMode(info) ? blockedMessage(info) : null;
  const off = disabled || busy;
  const offWhy = disabled ? tr("応答中・承認待ちの間は切り替えられません", "Can't switch while the CLI is responding or waiting for an answer") : undefined;
  return (
    <>
      {/* 切り替えられないセッション（Codex など）も、モデル名は見せる（下の帯を入力欄へまとめたため。DEC-20261212-merge-status-into-input） */}
      {info && !canSwitchModel(info) && modelLabel && (
        <span className="composer-model" title={tr("このセッションのモデル", "This session's model")}>
          {modelLabel}
        </span>
      )}
      {canSwitchModel(info) && modelLabel && (
        <select
          className="composer-select"
          aria-label={tr("モデルを切り替える", "Switch model")}
          title={offWhy ?? tr("このセッションのモデル。選ぶと /model を送ります", "This session's model. Choosing one sends /model")}
          value=""
          disabled={off}
          onChange={(e) => void switchModel(e.target.value)}
        >
          <option value="">{modelLabel}</option>
          {MODEL_ALIASES.map((m) => (
            <option key={m} value={m}>
              {m}
            </option>
          ))}
        </select>
      )}
      {canSwitchModel(info) && (
        <select
          className="composer-select"
          aria-label={tr("effort を切り替える", "Switch effort")}
          title={offWhy ?? tr("推論の労力。選ぶと /effort を送ります（表示はこの画面で送った値か、起動時の指定。指定がなければ「既定」。端末で変えた値は出ません）", "Reasoning effort. Choosing one sends /effort (shows the value sent from here or set at launch, otherwise “default”; changes made in the terminal aren't shown)")}
          value=""
          disabled={off}
          onChange={(e) => void switchEffort(e.target.value)}
        >
          <option value="">{effortLabel(effort, info?.effort)}</option>
          {EFFORT_LEVELS.map((x) => (
            <option key={x} value={x}>
              {x}
            </option>
          ))}
        </select>
      )}
      {info && showsMode(info) && (
        <select
          className="composer-select"
          aria-label={tr("権限モードを切り替える", "Switch permission mode")}
          title={offWhy ?? why ?? tr("権限モード。選ぶと Shift+Tab を送り、着いたことを確かめながら切り替えます", "Permission mode. Choosing one sends Shift+Tab and checks that it lands")}
          value={info.mode && info.modes?.includes(info.mode) ? info.mode : ""}
          disabled={off || !info.switchable}
          onChange={(e) => void switchMode(e.target.value)}
        >
          {/* 循環にないモード（bypassPermissions など）は、選択肢にない今の値として見せる */}
          {info.mode && !info.modes?.includes(info.mode) && <option value="">{modeLabel(info.mode)}</option>}
          {(info.modes ?? []).map((m) => (
            <option key={m} value={m}>
              {modeLabel(m)}
            </option>
          ))}
        </select>
      )}
    </>
  );
}
