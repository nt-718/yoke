// チャットの入力欄の下の「モデル」「権限モード」の切り替え（Claude Codeのみ）。純粋関数。
// どちらを出すかは CLI の名前でなく、session_mode_get が返す能力（modelSwitch・supported）で決める（DEC-20261212-model-picker-when-switchable）。
// モデルは稼働中のCLIへ `/model <別名>` を送る（DEC-20261128-chat-slash-commands の送り方）。権限モードは yoke（Rust）が
// Shift+Tab を1回ずつ送り、着地を確かめながら目的のモードまで進める（session_mode_set / session_mode_get）。
// 着地は、CLIが知らせるモードの変化（OpenTelemetry のイベント。DEC-20261202-confirm-mode-switch）か、会話ログのモードの行で確かめる。

import { MODEL_ALIASES } from "../assistant/context";
import { tr } from "../../shared/i18n";

export interface ModeInfo {
  supported: boolean;
  /** `/model <別名>`（MODEL_ALIASES）で切り替えられるか。Codex などでは false */
  modelSwitch?: boolean;
  mode?: string | null;
  source?: "live" | "transcript" | "hook" | "launch" | "unknown";
  switchable?: boolean;
  blocked?: "unknown" | "launchedLoose" | "outOfCycle" | "noSignal" | null;
  modes?: string[];
  /** 起動の引数で指定した effort（なければ null＝CLI の既定。DEC-20261223-hide-unknown-input-values） */
  effort?: string | null;
}

/** 切り替えに使えるモデルの別名（任意の文字列は送らない） */
export function modelCommand(alias: string): string | null {
  return MODEL_ALIASES.includes(alias) ? `/model ${alias}` : null;
}

/** 選べる effort（Claude Code 2.1.348 の --effort・/effort が受け付ける値。DEC-20261218-reasoning-effort） */
export const EFFORT_LEVELS = ["low", "medium", "high", "xhigh", "max"] as const;

/** 切り替えに使う effort の値（DEC-20261218-reasoning-effort。任意の文字列は送らない） */
export function effortCommand(level: string): string | null {
  return (EFFORT_LEVELS as readonly string[]).includes(level) ? `/effort ${level}` : null;
}

/** effort の表示：この画面で送った値 → 起動時の指定 → 既定（CLI の今の値は読めない。DEC-20261223-hide-unknown-input-values） */
export function effortLabel(sent: string | null, launched: string | null | undefined): string {
  const v = sent ?? launched;
  return v ? `effort ${v}` : tr("effort 既定", "effort default");
}

/** 権限モードを出すか。まだ分からない間は出さない（押せない「不明」を並べない。DEC-20261223-hide-unknown-input-values） */
export function showsMode(info: ModeInfo | null): boolean {
  return info?.supported === true && !!info.mode;
}

/** モデルの選択を出すか。能力が分かるまで（読み込み中・取得の失敗）は出さない */
export function canSwitchModel(info: ModeInfo | null): boolean {
  return info?.modelSwitch === true;
}

export function modeLabel(mode: string): string {
  switch (mode) {
    case "default":
      return tr("確認する（default）", "Ask (default)");
    case "acceptEdits":
      return tr("編集を許可（acceptEdits）", "Accept edits (acceptEdits)");
    case "plan":
      return tr("計画（plan）", "Plan (plan)");
    case "auto":
      return "auto";
    case "bypassPermissions":
      return "bypassPermissions";
    case "dontAsk":
      return "dontAsk";
    default:
      return mode;
  }
}

/** 切り替えられない理由（切り替えられるなら null） */
export function blockedMessage(info: ModeInfo): string | null {
  if (info.switchable) return null;
  switch (info.blocked) {
    case "unknown":
      return tr("現在のモードを会話ログで確認できません。メッセージを1回送ると分かります", "The current mode can't be confirmed from the conversation log yet. It becomes known after you send a message");
    case "launchedLoose":
      return tr("権限の確認を省く設定で起動したため、ここでは切り替えられません（端末で切り替えてください）", "Launched with permission checks relaxed, so it can't be switched here (use the terminal)");
    case "outOfCycle":
      return tr("現在のモード（bypassPermissions など）からは、ここでは切り替えられません（端末で切り替えてください）", "Can't switch from the current mode (e.g. bypassPermissions) here (use the terminal)");
    case "noSignal":
      return tr("このセッションではモードの変化を受け取れないため、ここでは切り替えられません（端末で切り替えてください）。トークン計測がオフのとき・更新前に起動したセッションです", "This session can't report mode changes, so it can't be switched here (use the terminal). This happens when token measurement is off or the session started before the update");
    default:
      return null;
  }
}
