// チャットの入力欄の下：モデル・effort・権限モードの切り替え（Claude Codeのみ。DEC-118・DEC-205）。
// 出すかどうかは session_mode_get の能力（modelSwitch・supported）で決める（DEC-175）。
import { useEffect, useState } from "react";
import { call, errorMessage, onDomainChanged } from "../../shared/ipc";
import { useUi } from "../../shared/store";
import { tr } from "../../shared/i18n";
import { MODEL_ALIASES } from "../assistant/context";
import { EFFORT_LEVELS, blockedMessage, canSwitchModel, effortCommand, modeLabel, modelCommand, type ModeInfo } from "./switchModes";

/** このアプリで送った effort（run ごと）。CLI の今の値は読めないため、送ったものを「送った値」として出す（DEC-205） */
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

  const supported = info?.supported === true;
  const why = info && supported ? blockedMessage(info) : null;
  const off = disabled || busy;
  const offWhy = disabled ? tr("応答中・承認待ちの間は切り替えられません", "Can't switch while the CLI is responding or waiting for an answer") : undefined;
  return (
    <>
      {/* 切り替えられないセッション（Codex など）も、モデル名は見せる（下の帯を入力欄へまとめたため。DEC-177） */}
      {info && !canSwitchModel(info) && modelLabel && (
        <span className="composer-model" title={tr("このセッションのモデル", "This session's model")}>
          {modelLabel}
        </span>
      )}
      {canSwitchModel(info) && (
        <select
          className="composer-select"
          aria-label={tr("モデルを切り替える", "Switch model")}
          title={offWhy ?? tr("このセッションのモデル。選ぶと /model を送ります", "This session's model. Choosing one sends /model")}
          value=""
          disabled={off || !modelLabel}
          onChange={(e) => void switchModel(e.target.value)}
        >
          <option value="">{modelLabel ?? tr("モデル不明", "Model unknown")}</option>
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
          title={offWhy ?? tr("推論の労力。選ぶと /effort を送ります（表示はこの画面から送った値。起動時の値や端末で変えた値は出ません）", "Reasoning effort. Choosing one sends /effort (shows the value sent from here; values set at launch or in the terminal aren't shown)")}
          value=""
          disabled={off}
          onChange={(e) => void switchEffort(e.target.value)}
        >
          <option value="">{effort ? `effort ${effort}` : "effort"}</option>
          {EFFORT_LEVELS.map((x) => (
            <option key={x} value={x}>
              {x}
            </option>
          ))}
        </select>
      )}
      {supported && (
        <select
          className="composer-select"
          aria-label={tr("権限モードを切り替える", "Switch permission mode")}
          title={offWhy ?? why ?? tr("権限モード。選ぶと Shift+Tab を送り、着いたことを確かめながら切り替えます", "Permission mode. Choosing one sends Shift+Tab and checks that it lands")}
          value={info?.mode && info.modes?.includes(info.mode) ? info.mode : ""}
          disabled={off || !info?.switchable}
          onChange={(e) => void switchMode(e.target.value)}
        >
          {!(info?.mode && info.modes?.includes(info.mode)) && <option value="">{info?.mode ? modeLabel(info.mode) : tr("モード不明", "Mode unknown")}</option>}
          {(info?.modes ?? []).map((m) => (
            <option key={m} value={m}>
              {modeLabel(m)}
            </option>
          ))}
        </select>
      )}
    </>
  );
}
