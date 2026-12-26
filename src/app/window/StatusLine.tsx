import { useUi } from "../navigation/store";
import { call } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { tr, plural } from "../../shared/i18n";
import { Branch } from "../../shared/ui";
import { projectColor } from "../../shared/format";
import { placeName, placeTip, usePlace } from "../../features/workspace/place";
import { jumpToNextAttention } from "../../features/workspace/actions";
import { useAssistant } from "../../features/assistant/store";
import { toggleAssistant, useSuspendedPanel } from "../../features/workspace/panels";
import { openAttention } from "../navigation/screens";

/**
 * ステータスライン（VS Code のステータスバー相当）。稼働数・対応待ち・入力途中のキーを出す。
 * キーの受け先（NORMAL／INSERT／TERMINAL）の表示は外した（DEC-20261205-remove-key-target-indicator。キーの説明は「?」の一覧にある）。
 */
export function StatusLine({ showcmd, openCount, liveCount }: { showcmd: string; openCount: number; liveCount: number }) {
  const { mode, navigate } = useUi();
  const place = usePlace((s) => s.place);
  return (
    <footer className="statusline" aria-label={tr("ステータスライン", "Status line")}>
      {/* いまの場所（DEC-20261205-show-branch-and-folder）：最後にフォーカスしたセッションのプロジェクト・作業フォルダ・ブランチ。押すとそのセッションへ */}
      {place && (
        <button className="sl-item sl-place" onClick={() => navigate({ screen: "session", id: place.runId })} title={placeTip(place)} aria-label={tr(`いまの場所: ${placeName(place)}${place.branch ? `・${place.branch}` : ""}`, `Current place: ${placeName(place)}${place.branch ? ` · ${place.branch}` : ""}`)}>
          <span className="proj-chip" style={{ background: projectColor(place.projectId) }} aria-hidden="true" />
          <span className="sl-place-name ellipsis">{placeName(place)}</span>
          {place.branch && (
            <span className="sl-place-branch ellipsis">
              <Branch>{place.branch}</Branch>
            </span>
          )}
        </button>
      )}
      {mode === "demo" && (
        <span className="sl-demo" title={tr("デモ用の架空データです。実データとは別のDB・フォルダに保存されています", "Sample data for the demo, stored in a separate database and folder from your real data")}>
          DEMO
        </span>
      )}
      <button className="sl-item" onClick={() => navigate({ screen: "workspace" })} title={tr("稼働中のセッション", "Running sessions")}>
        {tr(<>稼働 {liveCount}</>, <>Running {liveCount}</>)}
      </button>
      {/* 1件だけならその場面（チャットか、任せたことを決める画面）へ、2件以上は一覧へ（DEC-20261206-open-single-waiting） */}
      <button className={`sl-item ${openCount > 0 ? "sl-attn" : ""}`} onClick={() => (openCount === 1 ? void jumpToNextAttention() : openAttention())} aria-label={tr(`対応待ち ${openCount}件`, `${openCount} needing attention`)} title={openCount === 1 ? tr("あなたの返事を待っています：その場面を開く", "Waiting for your answer: open it") : tr("あなたの返事を待っているもの", "Waiting for your answer")}>
        {tr(<>{openCount > 0 ? "! " : ""}対応待ち {openCount}</>, <>{openCount > 0 ? "! " : ""}Attention {openCount}</>)}
      </button>
      <div className="spacer" />
      {showcmd && (
        <span className="sl-showcmd" aria-live="polite">
          {showcmd}
        </span>
      )}
      <AssistantToggle />
    </footer>
  );
}

/** ステータスラインの右端：アシスタント（DEC-20261128-assistant-and-proposals）の表示切替。確認待ちの変更案があれば件数を出す */
function AssistantToggle() {
  // 幅が足りずに隠しているときは、押すと閉じずに前へ出す（DEC-20261206-narrow-window-panels）
  const isOpen = useAssistant((s) => s.open);
  const suspended = useSuspendedPanel() === "assistant";
  const open = isOpen && !suspended;
  const toggle = toggleAssistant;
  const pending = useQuery(["proposals"], () => call<any[]>("proposal_list", { filter: { status: "pending", limit: 50 } }), []);
  const n = pending.data?.length ?? 0;
  return (
    <button className={`sl-item ${n > 0 ? "sl-attn" : ""}`} onClick={toggle} aria-pressed={open} title={tr(`アシスタント (⇧⌘I)${suspended ? "\n幅が足りないので隠しています。押すと右パネルの代わりに出します" : ""}${n > 0 ? `\n確認待ちの変更案 ${n}件` : ""}`, `Assistant (⇧⌘I)${suspended ? "\nHidden as there isn't room. Click to show it instead of the right panel" : ""}${n > 0 ? `\n${plural(n, "proposal")} awaiting your decision` : ""}`)}>
      {tr(<>アシスタント{n > 0 ? ` ${n}` : ""}</>, <>Assistant{n > 0 ? ` ${n}` : ""}</>)}
    </button>
  );
}
