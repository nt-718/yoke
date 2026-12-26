// S07 設定：一般（作業フォルダ・モデル・文脈・通知など）・表示・CLI（検出・計測・PATH）・データ・診断。検索で全部のタブから探せる（DEC-20261206-settings-search）。
import { MODEL_ALIASES } from "../../shared/models";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { HotkeyField } from "./HotkeyField";
import { PhoneSettings } from "./PhoneSettings";
import { TextSetting } from "./TextSetting";
import { useUi } from "../../app/navigation/store";
import { LANG_PREFS, langPrefLabel, parseLangPref, tr, labels, plural } from "../../shared/i18n";
import { INTEGRATION_HINT, INTEGRATION_LABEL, INTEGRATION_SCOPE } from "../../shared/integration";
import { askConfirm } from "../../shared/confirm";
import { Button, Card, ErrorBox, Field, Hint, Icon, KV, Loading, Modal, Pill, Tabs, Toggle } from "../../shared/ui";
import { PageHead } from "../../app/window/PageHead";
import { ADAPTER, fmtRelative, fmtTime } from "../../shared/format";
import { THEME_LABEL, parseThemePref, resolveTheme, systemPrefersLight, type ThemePref } from "../../shared/theme/theme";
import { OPACITY_MIN, PALETTES, PALETTE_IDS, parseOpacity, parsePalette, resolveColors } from "../../shared/theme/palette";
import { validModel } from "../assistant/context";
import { autocompactChoices, autocompactLabel } from "../context/autocompact";
import { cliContexts, parseCliContext } from "../context/cliContext";
import { matchesQuery, searchTextOf } from "./search";

const CAP_LABEL: Record<string, string> = labels(() => ({
  pty: tr("端末で起動", "Start in terminal"),
  initialPrompt: tr("最初のメッセージ", "First message"),
  resume: tr("会話の再開", "Resume conversation"),
  activityEvents: tr("承認待ち・応答終了", "Approval requests and finished responses"),
  sessionTokenUsage: tr("セッションのトークン", "Session tokens"),
  contextUsage: tr("コンテキスト使用率", "Context usage"),
  estimatedCost: tr("推定費用", "Estimated cost"),
  accountQuota: tr("アカウント利用枠", "Account usage limits"),
  accountHistory: tr("アカウント利用履歴", "Account usage history"),
  nativeMemoryRead: tr("CLIのメモリの参照", "Read CLI memory"),
  nativeSkillRead: tr("スキルの参照", "Read skills"),
  nativeSkillDeploy: tr("スキルの配置", "Deploy skills"),
  sessionSkills: tr("スキルの読み込み", "Load skills"),
  sessionIsolation: tr("文脈の絞り込み", "Narrow context"),
}));

type SettingsTab = "general" | "display" | "cli" | "data" | "diag";
const SETTINGS_TABS: SettingsTab[] = ["general", "display", "cli", "data", "diag"];

const settingsTabs = (): { id: SettingsTab; label: string; render: () => ReactNode }[] => [
  { id: "general", label: tr("一般", "General"), render: () => <GeneralSettings /> },
  { id: "display", label: tr("表示", "Display"), render: () => <DisplaySettings /> },
  { id: "cli", label: "CLI", render: () => <CliSettings /> },
  { id: "data", label: tr("データ", "Data"), render: () => <DataSettings /> },
  { id: "diag", label: tr("診断", "Diagnostics"), render: () => <DiagSettings /> },
];

export function Settings() {
  const routeTab = useUi((s) => s.route.id) as SettingsTab | undefined;
  // 開いたときは普段の設定（DEC-20261128-stress-free-usability）。見た目は「表示」、CLIの検出・能力・計測・PATHは「CLI」タブ（DEC-20261206-settings-search）
  const [tab, setTab] = useState<SettingsTab>(routeTab && SETTINGS_TABS.includes(routeTab) ? routeTab : "general");
  useEffect(() => {
    if (routeTab && SETTINGS_TABS.includes(routeTab)) setTab(routeTab);
  }, [routeTab]);
  // 検索（DEC-20261206-settings-search）：入力中は全部のタブから、当たった欄だけを並べる
  const [q, setQ] = useState("");
  const searching = q.trim() !== "";
  const tabs = settingsTabs();
  return (
    <div className="content">
      <h1 className="sr-only">{tr("設定", "Settings")}</h1>
      <ReturnBanner />
      <PageHead>
        {searching ? <span className="dim small settings-search-note">{tr("すべてのタブから", "In all tabs")}</span> : <Tabs value={tab} onChange={setTab} tabs={tabs} />}
        <input
          type="search"
          className="settings-search"
          value={q}
          placeholder={tr("設定を検索", "Search settings")}
          aria-label={tr("設定を検索", "Search settings")}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape" && !e.nativeEvent.isComposing && q) {
              e.stopPropagation();
              setQ("");
            }
          }}
        />
      </PageHead>
      {searching ? (
        <SettingsSearchResults
          q={q}
          tabs={tabs}
          onOpenTab={(id) => {
            setQ("");
            setTab(id);
          }}
        />
      ) : (
        tabs.find((t) => t.id === tab)?.render()
      )}
    </div>
  );
}

/**
 * 検索の結果（DEC-20261206-settings-search）：全部のタブを描いて、当たらない欄（カード）を隠す。欄の中で当たった項目は目立たせる。
 * 中身は非同期で読み込まれるので、変化のたびに絞り込み直す。
 */
function SettingsSearchResults({ q, tabs, onOpenTab }: { q: string; tabs: ReturnType<typeof settingsTabs>; onOpenTab: (id: SettingsTab) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [hits, setHits] = useState<number | null>(null);
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    const apply = () => {
      let total = 0;
      for (const sec of Array.from(root.querySelectorAll<HTMLElement>("[data-settings-tab]"))) {
        let n = 0;
        // 入れ子の欄は外側の欄でまとめて判定する
        const cards = Array.from(sec.querySelectorAll<HTMLElement>("section.card")).filter((c) => !c.parentElement?.closest("section.card"));
        for (const card of cards) {
          const hit = matchesQuery(searchTextOf(card), q);
          if (card.hidden === hit) card.hidden = !hit;
          if (!hit) continue;
          n++;
          for (const item of Array.from(card.querySelectorAll<HTMLElement>(".field, label.toggle"))) item.classList.toggle("search-hit", matchesQuery(searchTextOf(item), q));
        }
        if (sec.hidden === n > 0) sec.hidden = n === 0;
        total += n;
      }
      setHits(total);
    };
    apply();
    const mo = new MutationObserver(apply);
    mo.observe(root, { subtree: true, childList: true, characterData: true });
    return () => mo.disconnect();
  }, [q]);
  return (
    <div ref={ref} className="settings-search-results">
      {hits === 0 && <div className="empty">{tr("見つかりません", "No matches")}</div>}
      {tabs.map((t) => (
        <section key={t.id} data-settings-tab={t.id}>
          <h2 className="settings-search-tab">
            <button className="settings-search-tab-btn" onClick={() => onOpenTab(t.id)} title={tr("このタブを開く", "Open this tab")}>
              {t.label}
            </button>
          </h2>
          {t.render()}
        </section>
      ))}
    </div>
  );
}

/** 作業の途中で設定へ来た場合に、元の作業へ戻る導線。CLIが使えるようになったら強調する。 */
function ReturnBanner() {
  const returnTo = useUi((s) => s.returnTo);
  const returnBack = useUi((s) => s.returnBack);
  const clearReturn = useUi((s) => s.clearReturn);
  const agents = useQuery(["agents"], () => call<any[]>("agent_list"), []);
  if (!returnTo) return null;
  const ready = (agents.data ?? []).some((a) => a.selected && a.exists && (!returnTo?.adapter || a.adapter === returnTo.adapter));
  return (
    <div className={`notice return-banner ${ready ? "return-ready" : ""}`}>
      <span className="grow">
        {ready ? <Pill tone="teal">{tr("CLI 準備完了", "CLI ready")}</Pill> : <Pill tone="amber">{tr("CLI 未設定", "CLI not set up")}</Pill>}
      </span>
      <Button size="sm" variant={ready ? "primary" : "secondary"} icon="back" onClick={returnBack}>
        {tr("戻る", "Back")}
      </Button>
      <button className="iconbtn" aria-label={tr("戻る案内を閉じる", "Dismiss the back prompt")} title={tr("閉じる", "Close")} onClick={clearReturn}>
        <Icon name="close" size={14} />
      </button>
    </div>
  );
}

function CliSettings() {
  const toast = useUi((s) => s.toast);
  const agents = useQuery(["agents"], () => call<any[]>("agent_list"), []);
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  const [detecting, setDetecting] = useState(false);
  useEffect(() => {
    if (agents.data && agents.data.length === 0 && !detecting) {
      setDetecting(true);
      call("agent_detect")
        .catch(() => {})
        .finally(() => setDetecting(false));
    }
  }, [agents.data]); // eslint-disable-line react-hooks/exhaustive-deps
  const codex = settings.data?._codexAccountStatus;
  return (
    <>
      <Card
        title={<span title={tr("GUIアプリのPATHは普段のシェルと異なる場合があります。既知の導入場所・追加PATH・環境PATHから探し、解決した絶対パスを使います", "A GUI app's PATH can differ from your shell's. yoke searches known install locations, added PATH folders, and the environment PATH, then uses the resolved absolute path")}>CLI</span>}
        actions={
          <>
            <Button size="sm" icon="refresh" onClick={() => call("agent_detect").then(() => toast("success", tr("検出・診断しました", "Detected and diagnosed"))).catch((e) => toast("error", errorMessage(e)))} busyLabel={tr("診断中…", "Diagnosing…")}>
              {tr("検出", "Detect")}
            </Button>
            <Button size="sm" title={tr("Claude Code の場所を指定", "Choose the location of Claude Code")} onClick={() => call<any>("agent_register_manual", { adapter: "claude_code" }).catch((e) => toast("error", errorMessage(e)))}>
              {tr("＋ Claude Code", "+ Claude Code")}
            </Button>
            <Button size="sm" title={tr("Codex の場所を指定", "Choose the location of Codex")} onClick={() => call<any>("agent_register_manual", { adapter: "codex" }).catch((e) => toast("error", errorMessage(e)))}>
              {tr("＋ Codex", "+ Codex")}
            </Button>
          </>
        }
      >
        <ErrorBox error={agents.error} onRetry={agents.reload} />
        {detecting && <Loading label={tr("検出中", "Detecting")} />}
        {!detecting && agents.data && agents.data.length === 0 && (
          <div className="notice notice-amber">
            {tr("CLIなし", "No CLI")}
            <div className="small">
              {([["Claude Code", "https://code.claude.com/docs"], ["Codex", "https://developers.openai.com/codex"]] as const).map(([n, url]) => (
                <a key={n} href="#" style={{ marginRight: 12 }} onClick={(e) => { e.preventDefault(); call("open_external", { url }).catch(() => {}); }}>
                  {n} ↗
                </a>
              ))}
            </div>
          </div>
        )}
        {(agents.data ?? []).map((a) => (
          <div key={a.id} className="attn" style={{ background: "var(--panel-2)" }}>
            <div className="row row-wrap">
              <input type="radio" checked={a.selected} onChange={() => call("agent_select", { id: a.id })} aria-label={tr("使用する", "Use this")} />
              <b>{ADAPTER[a.adapter]}</b>
              <span className="mono small">{a.displayPath}</span>
              {a.resolvedPath && a.resolvedPath !== a.path && <span className="dim small mono">→ {a.resolvedPath}</span>}
              <Pill>{a.origin === "manual" ? tr("手動", "Manual") : tr("検出", "Detected")}</Pill>
              {!a.exists && <Pill tone="red">{tr("なし", "Missing")}</Pill>}
              <div className="spacer" />
              <span className="small">{a.version ?? tr("不明", "Unknown")}</span>
              <Button size="sm" title={fmtRelative(a.probedAt)} onClick={() => call("agent_probe", { id: a.id })} busyLabel={tr("診断中…", "Diagnosing…")}>
                {tr("診断", "Diagnose")}
              </Button>
            </div>
            {a.probeError && <div className="notice notice-amber small">{a.probeError}</div>}
            <details className="advanced">
            <summary>{tr("能力", "Capabilities")}</summary>
            <table className="tbl">
              <tbody>
                {Object.entries(a.capabilities ?? {}).map(([k, c]: [string, any]) => (
                  <tr key={k}>
                    <td title={c.reason}>{CAP_LABEL[k] ?? k}</td>
                    <td className="num">
                      <Pill tone={c.value === "true" ? "teal" : c.value === "false" ? "muted" : "amber"}>{c.value === "true" ? tr("対応", "Supported") : c.value === "false" ? tr("非対応", "Not supported") : tr("不明", "Unknown")}</Pill>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            </details>
          </div>
        ))}
      </Card>
      <Card
        title={<Hint text={tr("読み取り専用。取得した利用枠はセッションへ割り当てません", "Read-only. Usage limits aren't assigned to sessions")}>{tr("Codexアカウント", "Codex account")}</Hint>}
        actions={
          <Button size="sm" onClick={() => call("codex_account_refresh").then(() => toast("success", tr("取得しました", "Refreshed"))).catch((e) => toast("error", errorMessage(e)))} busyLabel={tr("取得中…", "Refreshing…")}>
            {tr("取得", "Refresh")}
          </Button>
        }
      >
        {codex ? (
          <KV
            items={[
              [tr("状態", "Status"), codex.ok ? <Pill tone="teal">{tr("取得済み", "Retrieved")}</Pill> : <Pill tone="red">{tr("失敗", "Failed")}</Pill>],
              [tr("アカウント", "Account"), codex.display ?? "—"],
              [tr("種別", "Kind"), codex.kind ?? "—"],
              [tr("利用枠", "Usage limits"), codex.rateLimitsError ?? tr("取得済み", "Retrieved")],
              [tr("利用履歴", "Usage history"), codex.usageError ?? tr("取得済み", "Retrieved")],
              [tr("紐付け", "Link"), codex.ptyLink ?? tr("未確認", "Not verified")],
              [tr("エラー", "Error"), codex.error ?? "—"],
              [tr("取得日時", "Retrieved at"), fmtTime(codex.checkedAt)],
            ]}
          />
        ) : (
          <div className="dim">{tr("未取得", "Not available")}</div>
        )}
      </Card>
      <CliExtraSettings />
      <YokeCliSettings
        allowed={(settings.data?.controlActAllowedAgents as string[] | undefined) ?? []}
        allowedOpen={(settings.data?.controlOpenAllowedAgents as string[] | undefined) ?? []}
      />
    </>
  );
}

const AUDIT_OUTCOME: Record<string, [string, string]> = labels(() => ({ ok: [tr("成功", "Succeeded"), "teal"], error: [tr("失敗", "Failed"), "red"], denied: [tr("拒否", "Denied"), "amber"] }));

/** yoke-cli（docs/15-cli-control-plan.md）：PATHへのリンク、確認なしで許可したエージェント、操作の記録。 */
function YokeCliSettings({ allowed, allowedOpen }: { allowed: string[]; allowedOpen: string[] }) {
  const toast = useUi((s) => s.toast);
  const link = useQuery([], () => call<any>("cli_link_status"), []);
  const profiles = useQuery(["profiles"], () => call<any[]>("profile_list"), []);
  const audit = useQuery(["control_confirm", "runs", "remote"], () => call<any[]>("control_audit_list", { limit: 20 }), []);
  const [confirmLink, setConfirmLink] = useState(false);
  const l = link.data;
  const agentName = (id: string) => (profiles.data ?? []).find((p) => p.id === id)?.name ?? tr(`（削除済み ${id}）`, `(deleted ${id})`);
  const install = () =>
    call<any>("cli_link_install")
      .then(() => {
        setConfirmLink(false);
        link.reload();
        toast("success", tr("yoke-cli を PATH に入れました", "Added yoke-cli to PATH"));
      })
      .catch((e) => toast("error", errorMessage(e)));
  const remembered = [
    ...allowed.map((id) => ({ id, key: "controlActAllowedAgents", what: tr("起動・送信", "Launch and send"), rest: allowed })),
    ...allowedOpen.map((id) => ({ id, key: "controlOpenAllowedAgents", what: tr("開く", "Open"), rest: allowedOpen })),
  ];
  const disallow = (r: (typeof remembered)[number]) =>
    call("settings_update", { patch: { [r.key]: r.rest.filter((a) => a !== r.id) } }).catch((e) => toast("error", errorMessage(e)));
  return (
    <Card title="yoke-cli">
      <ErrorBox error={link.error} onRetry={link.reload} />
      {l && (
        <KV
          items={[
            [
              "PATH",
              l.state === "linked" ? (
                <Pill tone="teal">{tr("追加済み", "Added")}</Pill>
              ) : l.state === "missing" ? (
                <Button size="sm" onClick={() => setConfirmLink(true)}>
                  {tr("追加", "Add")}
                </Button>
              ) : l.state === "target_missing" ? (
                <Pill tone="amber">{tr("yoke-cli なし", "No yoke-cli")}</Pill>
              ) : (
                <Pill tone="amber">{l.state === "other_link" ? tr(`別のリンク先: ${l.otherTarget}`, `Links elsewhere: ${l.otherTarget}`) : tr("別のファイルあり", "Another file exists")}</Pill>
              ),
            ],
            [tr("リンク", "Link"), <span className="mono small">{l.linkPath}</span>],
            [tr("本体", "Binary"), <span className="mono small">{l.target}</span>],
          ]}
        />
      )}
      {l?.state === "linked" && !l.dirInAppPath && (
        <div className="dim small" title={tr("GUIアプリからはログインシェルの PATH が見えないため、参考情報です", "For reference only: a GUI app can't see your login shell's PATH")}>
          {l.linkDir}
        </div>
      )}
      <h3 style={{ margin: "12px 0 6px" }}>{tr("常に許可", "Always allowed")}</h3>
      {remembered.length === 0 ? (
        <div className="dim small">{tr("なし", "None")}</div>
      ) : (
        remembered.map((r) => (
          <div key={`${r.key}:${r.id}`} className="row small" style={{ padding: "4px 0", borderBottom: "1px solid var(--border-soft)" }}>
            <span className="grow">
              {agentName(r.id)} <span className="dim">{r.what}</span>
            </span>
            <Button size="sm" onClick={() => disallow(r)}>
              {tr("取消", "Revoke")}
            </Button>
          </div>
        ))
      )}
      <h3 style={{ margin: "12px 0 6px" }}>{tr("最近の操作", "Recent operations")}</h3>
      <ErrorBox error={audit.error} onRetry={audit.reload} />
      {(audit.data ?? []).length === 0 && <div className="dim small">{tr("なし", "None")}</div>}
      {(audit.data ?? []).length > 0 && (
        <table className="tbl">
          <tbody>
            {(audit.data ?? []).map((a) => {
              const [label, tone] = AUDIT_OUTCOME[a.outcome] ?? [a.outcome, "muted"];
              return (
                <tr key={a.id}>
                  <td className="dim small" style={{ width: 110 }}>
                    {fmtRelative(a.at)}
                  </td>
                  <td className="mono small">{a.method}</td>
                  <td className="small">{a.callerKind === "run" ? (a.callerLabel ?? tr("セッション", "Sessions")) : a.callerKind === "device" ? (a.callerDevice ?? tr("スマホ", "Phone")) : tr("人", "Person")}</td>
                  <td className="mono small ellipsis">{a.target ?? ""}</td>
                  <td>
                    <Pill tone={tone} title={a.message ?? undefined}>
                      {label}
                    </Pill>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {confirmLink && l && (
        <Modal
          title={tr("PATH に追加", "Add to PATH")}
          onClose={() => setConfirmLink(false)}
          footer={
            <>
              <Button onClick={() => setConfirmLink(false)}>{tr("キャンセル", "Cancel")}</Button>
              <Button variant="primary" onClick={install}>
                {tr("追加", "Add")}
              </Button>
            </>
          }
        >
          <KV
            items={[
              [tr("リンク", "Link"), <span className="mono small">{l.linkPath}</span>],
              [tr("リンク先", "Target"), <span className="mono small">{l.target}</span>],
            ]}
          />
        </Modal>
      )}
    </Card>
  );
}

/** キーボード操作（DEC-20261126-editor-style-controls）。vim キーはこの端末の表示上の設定なので、保存はこの端末（localStorage）に限る。 */
function KeyboardSettings({ s, save }: { s: any; save: (patch: any) => Promise<boolean> }) {
  const { vimKeys, setVimKeys, setHelp } = useUi();
  return (
    <Card title={tr("キーボード", "Keyboard")} actions={<Button size="sm" onClick={() => setHelp(true)}>{tr("キー一覧", "Keyboard shortcuts")}</Button>}>
      <Toggle checked={vimKeys} onChange={setVimKeys} label={tr("vim キー", "vim keys")} hint={tr("j/k・gg/G・/・:・? など。入力欄と端末の外だけで効きます", "j/k, gg/G, /, :, ? and so on. Active only outside input fields and terminals")} />
      <HotkeyField value={s.globalHotkey ?? ""} onSave={(v) => save({ globalHotkey: v })} />
    </Card>
  );
}

/** デザイン（配色テーマ）と背景透過（DEC-20261128-color-themes-and-transparency）。選ぶとすぐに保存して切り替える */
function AppearanceSettings({ s, setS, save }: { s: any; setS: (v: any) => void; save: (patch: any) => Promise<unknown> }) {
  const toast = useUi((st) => st.toast);
  const mode = resolveTheme(parseThemePref(s.theme), systemPrefersLight());
  const palette = parsePalette(s.palette);
  const [opacity, setOpacity] = useState<number | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const shownOpacity = opacity ?? parseOpacity(s.windowOpacity);
  const changeOpacity = (v: number) => {
    setOpacity(v);
    window.clearTimeout(timer.current);
    // ドラッグ中は保存をまとめる（保存するとすぐ見た目に反映される）
    timer.current = window.setTimeout(() => {
      call("settings_update", { patch: { windowOpacity: v } }).catch((e) => toast("error", errorMessage(e)));
    }, 250);
  };
  return (
    <>
      <div className="field">
        <span className="field-label" id="palette-label">
          {tr("デザイン", "Theme")}
        </span>
        <div className="palette-choices" role="radiogroup" aria-labelledby="palette-label">
          {PALETTE_IDS.map((id) => {
            const c = resolveColors(id, mode).base;
            return (
              <label key={id} className={`palette-choice ${palette === id ? "on" : ""}`}>
                <input
                  type="radio"
                  name="palette"
                  checked={palette === id}
                  onChange={() => {
                    setS({ ...s, palette: id });
                    void save({ palette: id });
                  }}
                />
                <span className="palette-swatch" aria-hidden="true" title={PALETTES[id].source} style={{ background: c.bg, borderColor: c.line }}>
                  <span style={{ color: c.fg }}>Aa</span>
                  {[c.blue, c.cyan, c.green, c.orange, c.red].map((x) => (
                    <span key={x} className="palette-dot" style={{ background: x }} />
                  ))}
                </span>
                <span>{PALETTES[id].label}</span>
              </label>
            );
          })}
        </div>
      </div>
      <div className="field">
        <Toggle
          checked={s.windowTransparent === true}
          onChange={(v) => {
            setS({ ...s, windowTransparent: v });
            void save({ windowTransparent: v });
          }}
          label={tr("背景を透過", "Transparent background")}
        />
        {s.windowTransparent === true && <>
        <label className="range-row">
          <span>{tr("不透明度", "Opacity")}</span>
          <input
            type="range"
            min={OPACITY_MIN}
            max={1}
            step={0.05}
            value={shownOpacity}
            onChange={(e) => changeOpacity(Number(e.target.value))}
            aria-valuetext={`${Math.round(shownOpacity * 100)}%`}
          />
          <span className="mono">{Math.round(shownOpacity * 100)}%</span>
        </label>
        <Toggle
          checked={s.windowBlur !== false}
          onChange={(v) => {
            setS({ ...s, windowBlur: v });
            void save({ windowBlur: v });
          }}
          label={tr("ぼかす", "Blur")}
        />
        </>}
      </div>
      <div className="field">
        <Toggle
          checked={s.windowTitleBarHidden !== false}
          onChange={(v) => {
            setS({ ...s, windowTitleBarHidden: v });
            void save({ windowTitleBarHidden: v });
          }}
          label={tr("タイトルバーを隠す", "Hide title bar")}
          hint={tr("上端の空いた所をドラッグして動かします\n閉じる ⇧⌘W・しまう ⌘M・全画面 ⌃⌘F", "Drag the empty area at the top to move the window\nClose ⇧⌘W · Minimize ⌘M · Full screen ⌃⌘F")}
        />
      </div>
    </>
  );
}

/** 設定の読み込みと保存。失敗したら false を返し、表示を保存済みの値へ戻す */
function useSettings() {
  const toast = useUi((s) => s.toast);
  const q = useQuery(["settings"], () => call<any>("settings_get"), []);
  const [s, setS] = useState<any>(null);
  useEffect(() => {
    if (q.data) setS(q.data);
  }, [q.data]);
  const save = async (patch: any): Promise<boolean> => {
    setS((cur: any) => ({ ...cur, ...patch }));
    try {
      await call("settings_update", { patch });
      return true;
    } catch (e) {
      toast("error", errorMessage(e));
      setS(q.data);
      q.reload();
      return false;
    }
  };
  return { s, setS, save };
}

const num = (v: string) => Number(v.trim());

/** 一般：普段の設定。よく変えるもの（作業フォルダ・モデル・文脈・通知）を先に並べる（DEC-20261206-settings-search） */
function GeneralSettings() {
  const toast = useUi((s) => s.toast);
  const { s, save } = useSettings();
  if (!s) return <Loading />;
  const saveModel = (key: string) => (v: string) => {
    const m = v.trim();
    if (!validModel(m)) {
      toast("error", tr("モデル名に使えない文字があります", "The model name has invalid characters"));
      return false;
    }
    return save({ [key]: m });
  };
  return (
    <div className="settings-cols">
      <Card
        title={tr("作業フォルダ", "Working folder")}
        actions={
          <Button
            size="sm"
            icon="folder"
            title={tr("本線の置き場にフォルダを追加します", "Adds a folder to the main clone locations")}
            onClick={async () => {
              try {
                const r = await call<any>("project_pick_folder", { title: tr("本線のクローンの置き場を選択", "Choose where your main clones live") });
                if (r?.cancelled) return;
                await save({ sourceRoots: Array.from(new Set([...(s.sourceRoots ?? []), r.displayPath])) });
              } catch (e) {
                toast("error", errorMessage(e));
              }
            }}
          >
            {tr("置き場を追加", "Add location")}
          </Button>
        }
      >
        <TextSetting
          label={tr("本線の置き場", "Main clone locations")}
          hint={tr("clone してきたリポジトリを置くフォルダ（例: ~/dev/main）。プロジェクトの作成で、ここのリポジトリ（直下と1つ下）から選びます。1行に1つ、絶対パスか ~/ から", "Folders holding your cloned repositories (e.g. ~/dev/main). New projects pick repositories from here (direct children and one level down). One per line, absolute or starting with ~/")}
          multiline
          mono
          value={(s.sourceRoots ?? []).join("\n")}
          onSave={(v) => save({ sourceRoots: v.split("\n").map((x) => x.trim()).filter(Boolean) })}
        />
        <TextSetting label={tr("作成先", "Location")} hint={tr("絶対パスか ~/ から", "An absolute path or one starting with ~/")} mono placeholder="~/dev/worktrees" value={s.workspaceUnitsRoot ?? ""} onSave={(v) => save({ workspaceUnitsRoot: v.trim() })} />
        <Toggle checked={s.workspaceGuide !== false} onChange={(v) => save({ workspaceGuide: v })} label={tr("作業場所の案内をエージェントに渡す", "Tell agents about their working place")} hint={tr("本線のクローンでは変更の前に作業フォルダを作り、作業フォルダでは本線で試す手順を渡します", "In the main clone: create a working folder before changing files. In a working folder: how to test in the main clone")} />
      </Card>
      <Card title={<Hint text={tr("エージェントにモデルがないときに使います", "Used when the agent has no model set")}>{tr("モデル", "Model")}</Hint>}>
        <datalist id="claude-model-aliases">
          {MODEL_ALIASES.map((m) => (
            <option key={m} value={m} />
          ))}
        </datalist>
        <div className="grid grid-2">
          <TextSetting label="Claude Code" list="claude-model-aliases" placeholder={tr("CLIの既定", "CLI default")} value={s.defaultModelClaude ?? ""} onSave={saveModel("defaultModelClaude")} />
          <TextSetting label="Codex" placeholder={tr("CLIの既定", "CLI default")} value={s.defaultModelCodex ?? ""} onSave={saveModel("defaultModelCodex")} />
        </div>
      </Card>
      <Card title={tr("文脈", "Context")}>
        <TextSetting
          label={tr("会話の量の目安（トークン）", "Conversation size guide (tokens)")}
          hint={tr("これを超えるとペインの ctx の色が変わります。0 で使いません", "The pane's ctx changes color above this. 0 turns it off")}
          type="number"
          min={0}
          max={2000000}
          value={String(s.contextWarnTokens ?? 200000)}
          onSave={(v) => save({ contextWarnTokens: num(v) })}
        />
        <Field
          label={tr("エージェントなしで読み込む文脈", "Context to load without an agent")}
          hint={`${tr("エージェントを選ばずに起動するとき、Claude Code が自分で読み込むもの。Codex は絞れません", "What Claude Code loads by itself when you start without an agent. Can't be narrowed for Codex")}\n${cliContexts().find((c) => c.value === parseCliContext(s.agentlessCliContext))?.hint ?? ""}`}
        >
          <select value={parseCliContext(s.agentlessCliContext)} onChange={(e) => save({ agentlessCliContext: e.target.value })}>
            {cliContexts().map((c) => (
              <option key={c.value} value={c.value}>
                {c.label}
              </option>
            ))}
          </select>
        </Field>
        <Field label={tr("自動で圧縮する量", "Auto-compact at")} hint={tr("会話がこの量になると CLI が要約して続けます（Claude Code の --autocompact・Codex の model_auto_compact_token_limit）。エージェントごとに変えられます", "The CLI summarizes and continues at this size (Claude Code's --autocompact, Codex's model_auto_compact_token_limit). Agents can override it")}>
          <select value={String(s.autocompactTokens ?? 0)} onChange={(e) => save({ autocompactTokens: Number(e.target.value) })}>
            <option value="0">{autocompactLabel(0)}</option>
            {autocompactChoices(s.autocompactTokens).map((n) => (
              <option key={n} value={String(n)}>
                {autocompactLabel(n)}
              </option>
            ))}
          </select>
        </Field>
      </Card>
      <Card title={tr("通知", "Notifications")}>
        <div className="col">
          <Toggle checked={s.notificationsEnabled} onChange={(v) => save({ notificationsEnabled: v })} label={tr("macOS通知", "macOS notifications")} hint={tr("通知を閉じても承認にはなりません", "Closing a notification doesn't approve anything")} />
          <Toggle checked={s.notifyApproval} disabled={!s.notificationsEnabled} onChange={(v) => save({ notifyApproval: v })} label={tr("承認待ち", "Needs approval")} />
          <Toggle checked={s.notifyInput} disabled={!s.notificationsEnabled} onChange={(v) => save({ notifyInput: v })} label={tr("入力待ち", "Needs input")} />
          <Toggle checked={s.notifyError} disabled={!s.notificationsEnabled} onChange={(v) => save({ notifyError: v })} label={tr("異常終了", "Crashed")} />
          <Toggle checked={s.notifyQuota} disabled={!s.notificationsEnabled} onChange={(v) => save({ notifyQuota: v })} label={tr("利用枠", "Usage limits")} hint={tr("同じ枠で、各しきい値につき1回", "Once per threshold for the same limit")} />
        </div>
        <div className="grid grid-2" style={{ marginTop: 10 }}>
          <TextSetting
            label={tr("しきい値（%）", "Thresholds (%)")}
            hint={tr("カンマ区切り", "Comma-separated")}
            value={(s.quotaThresholds ?? []).join(", ")}
            onSave={(v) => save({ quotaThresholds: v.split(",").map((x) => Number(x.trim())).filter((x) => x > 0 && x <= 100) })}
          />
          <TextSetting label={tr("古い値（分）", "Stale after (minutes)")} hint={tr("取得からこの時間が過ぎた利用枠を「古い値」とします", "Usage limits older than this are shown as Stale")} type="number" value={String(s.quotaStaleMinutes)} onSave={(v) => save({ quotaStaleMinutes: num(v) })} />
        </div>
      </Card>
      <PhoneSettings enabled={s.remoteEnabled === true} publicHost={s.remotePublicHost ?? ""} save={save} />
      <KeyboardSettings s={s} save={save} />
      <Card title={tr("アプリ", "App")}>
        <TextSetting label={tr("タイムゾーン", "Time zone")} hint={tr("日別の集計の区切り", "Where each day starts in daily totals")} value={s.timezone ?? ""} onSave={(v) => save({ timezone: v.trim() })} />
        <Toggle checked={s.closeHidesWindow} onChange={(v) => save({ closeHidesWindow: v })} label={tr("閉じても動かし続ける", "Keep running when closed")} hint={tr("ウィンドウを閉じても、アプリとセッションは動き続けます", "The app and its sessions keep running after you close the window")} />
      </Card>
      <ExternalAppSettings s={s} save={save} />
      <AiWorkSettings s={s} save={save} />
      <Card title={<Hint text={tr("Claude Codeのチャットで、応答のあとに次の指示の候補を入力欄へ薄く出します（Tabで入力）。候補の生成ごとに短いモデル呼び出しが1回発生し、利用枠・料金を消費します", "In Claude Code chats, shows a suggested next instruction in the input box after each response (Tab to use it). Each suggestion makes one short model call, which uses your quota or costs")}>{tr("次の指示の候補", "Next-prompt suggestions")}</Hint>}>
        <Toggle checked={s.promptSuggestEnabled === true} onChange={(v) => save({ promptSuggestEnabled: v })} label={tr("候補を出す", "Show suggestions")} hint={tr("既定はオフ。会話の末尾を claude -p に渡して作ります", "Off by default. The tail of the conversation is passed to claude -p")} />
        <TextSetting label={tr("候補のモデル", "Suggestion model")} list="claude-model-aliases" placeholder="haiku" value={s.promptSuggestModel ?? ""} onSave={saveModel("promptSuggestModel")} />
      </Card>
    </div>
  );
}

/** 表示（DEC-20261206-settings-search）：言語・配色・デザイン・表示倍率・端末の文字。普段の設定（一般）から分けた */
function DisplaySettings() {
  const { s, setS, save } = useSettings();
  if (!s) return <Loading />;
  return (
    <div className="settings-cols">
      <Card title={tr("表示", "Display")}>
        <div className="field">
          <span className="field-label" id="lang-label">{tr("言語", "Language")}</span>
          <div className="seg" role="radiogroup" aria-labelledby="lang-label">
            {LANG_PREFS.map((l) => (
              <label key={l} className={`seg-item ${parseLangPref(s.language) === l ? "on" : ""}`}>
                <input type="radio" name="language" checked={parseLangPref(s.language) === l} onChange={() => void save({ language: l })} />
                {langPrefLabel(l)}
              </label>
            ))}
          </div>
        </div>
        <div className="field">
          <span className="field-label" id="theme-label">{tr("配色", "Appearance")}</span>
          <div className="seg" role="radiogroup" aria-labelledby="theme-label">
            {(["system", "dark", "light"] as ThemePref[]).map((t) => (
              <label key={t} className={`seg-item ${parseThemePref(s.theme) === t ? "on" : ""}`}>
                <input type="radio" name="theme" checked={parseThemePref(s.theme) === t} onChange={() => void save({ theme: t })} />
                {THEME_LABEL[t]}
              </label>
            ))}
          </div>
        </div>
        <AppearanceSettings s={s} setS={setS} save={save} />
        <Field label={tr("表示倍率", "Zoom")}>
          <select value={s.uiScale} onChange={(e) => save({ uiScale: Number(e.target.value) })}>
            {[0.9, 1, 1.1, 1.25, 1.4].map((v) => (
              <option key={v} value={v}>
                {Math.round(v * 100)}%
              </option>
            ))}
          </select>
        </Field>
      </Card>
      <Card title={tr("端末", "Terminal")}>
        <TextSetting label={tr("フォントサイズ", "Font size")} type="number" min={9} max={28} value={String(s.terminalFontSize)} onSave={(v) => save({ terminalFontSize: num(v) })} />
        <TextSetting label={tr("フォント", "Font")} value={s.terminalFontFamily ?? ""} onSave={(v) => save({ terminalFontFamily: v })} />
        <Toggle checked={!!s.terminalOptionAsMeta} onChange={(v) => save({ terminalOptionAsMeta: v })} label={tr("⌥ をメタキーにする", "Use ⌥ as Meta")} hint={tr("端末とエディタのペインで、⌥＋キーを Esc＋キーとして送ります。⌥ での記号の入力はできなくなります（⌥¥ の \\ は除く）", "In terminal and editor panes, sends ⌥+key as Esc+key. You can't type symbols with ⌥ (except \\ with ⌥¥)")} />
        <Toggle checked={!!s.terminalScreenReader} onChange={(v) => save({ terminalScreenReader: v })} label={tr("スクリーンリーダー", "Screen reader")} hint={tr("端末の内容を VoiceOver などへ公開します", "Exposes terminal contents to VoiceOver and similar tools")} />
      </Card>
    </div>
  );
}

/** CLIへの計測の既定（hooks・status line・OpenTelemetry）と追加の PATH（DEC-20261206-settings-search で「一般」から移した） */
function CliExtraSettings() {
  const toast = useUi((x) => x.toast);
  const { s, save } = useSettings();
  if (!s) return <Loading />;
  const integ = s.defaultIntegration;
  const saveInteg = (patch: any) => save({ defaultIntegration: { ...integ, ...patch } });
  return (
    <>
      <Card title={<Hint text={tr(`Claude Code。${INTEGRATION_SCOPE.settings}`, `Claude Code. ${INTEGRATION_SCOPE.settings}`)}>{tr("計測の既定", "Default measurement")}</Hint>}>
        <div className="col">
          <Toggle checked={integ.activityEvents} onChange={(v) => saveInteg({ activityEvents: v })} label={INTEGRATION_LABEL.activityEvents} hint={INTEGRATION_HINT.activityEvents} />
          <Toggle checked={integ.statusline} onChange={(v) => saveInteg({ statusline: v })} label={INTEGRATION_LABEL.statusline} hint={INTEGRATION_HINT.statusline} />
          {integ.statusline && (
            <select value={integ.statuslineMode} onChange={(e) => saveInteg({ statuslineMode: e.target.value })} aria-label={tr("既存の status line", "Existing status line")}>
              <option value="wrap">{tr("既存の表示を残す", "Keep the existing status line")}</option>
              <option value="skip">{tr("既存があれば使わない", "Skip if one exists")}</option>
            </select>
          )}
          <Toggle checked={integ.telemetry} onChange={(v) => saveInteg({ telemetry: v })} label={INTEGRATION_LABEL.telemetry} hint={INTEGRATION_HINT.telemetry} />
        </div>
      </Card>
      <Card
        title="PATH"
        actions={
          <Button
            size="sm"
            title={tr("ログインシェルの起動ファイルを実行して読み込みます", "Runs your login shell's startup files to read it")}
            onClick={async () => {
              try {
                const r = await call<any>("settings_read_shell_path");
                await save({ extraPathDirs: Array.from(new Set([...(s.extraPathDirs ?? []), ...r.dirs])) });
                toast("info", tr(`${r.dirs.length}件`, `${plural(r.dirs.length, "folder")}`));
              } catch (e) {
                toast("error", errorMessage(e));
              }
            }}
          >
            {tr("読み込む", "Load")}
          </Button>
        }
      >
        <TextSetting label={tr("追加のフォルダ", "Additional folders")} hint={tr("1行に1つ、絶対パス", "One absolute path per line")} multiline value={(s.extraPathDirs ?? []).join("\n")} onSave={(v) => save({ extraPathDirs: v.split("\n").map((x) => x.trim()).filter(Boolean) })} />
      </Card>
    </>
  );
}

/** ワークスペースの「開く」ボタンで使う既定のアプリ。導入済みの許可リストのアプリだけを選べる。 */
function ExternalAppSettings({ s, save }: { s: any; save: (patch: any) => Promise<boolean> }) {
  const apps = useQuery(["settings"], () => call<any>("external_apps"), []);
  const list: any[] = apps.data?.apps ?? [];
  const opts = (kind: string) => list.filter((a) => a.kind === kind);
  const ed = useQuery(["settings"], () => call<any>("editor_status"), []);
  const pane: string = s.paneEditor ?? "";
  const [customOpen, setCustomOpen] = useState(false);
  const custom = customOpen || !["", "nvim", "vim"].includes(pane);
  const auto = list.find((a) => a.id === apps.data?.defaultEditor)?.label;
  return (
    <Card title={tr("アプリ連携", "App integration")}>
      <div className="grid grid-2">
        <Field label={tr("エディタ", "Editor")}>
          <select value={s.defaultEditor ?? ""} onChange={(e) => save({ defaultEditor: e.target.value })}>
            <option value="">{tr(<>自動{auto ? `（${auto}）` : ""}</>, <>Automatic{auto ? ` (${auto})` : ""}</>)}</option>
            {opts("editor").map((a) => (
              <option key={a.id} value={a.id} disabled={!a.available}>
                {a.label}
              </option>
            ))}
          </select>
        </Field>
        <Field label={tr("ターミナル", "Terminal")}>
          <select value={s.defaultTerminalApp ?? ""} onChange={(e) => save({ defaultTerminalApp: e.target.value })}>
            <option value="">{tr("自動", "Automatic")}</option>
            {opts("terminal").map((a) => (
              <option key={a.id} value={a.id} disabled={!a.available}>
                {a.label}
              </option>
            ))}
          </select>
        </Field>
      </div>
      <Field label={tr("ペインのエディタ", "Pane editor")} hint={ed.data?.path} note={ed.data && !ed.data.available ? <span className="amber">{ed.data.reason}</span> : undefined}>
        <select
          value={custom ? "custom" : pane}
          onChange={(e) => {
            const v = e.target.value;
            setCustomOpen(v === "custom");
            if (v !== "custom") void save({ paneEditor: v }).then(() => ed.reload());
          }}
        >
          <option value="">{tr("自動（nvim）", "Automatic (nvim)")}</option>
          <option value="nvim">nvim</option>
          <option value="vim">vim</option>
          <option value="custom">{tr("その他", "Other")}</option>
        </select>
      </Field>
      {custom && (
        <TextSetting
          label={tr("実行ファイル", "Executable")}
          mono
          placeholder="/opt/homebrew/bin/nvim"
          value={["", "nvim", "vim"].includes(pane) ? "" : pane}
          onSave={async (v) => {
            const ok = await save({ paneEditor: v.trim() });
            ed.reload();
            return ok;
          }}
        />
      )}
      <Toggle checked={s.shellPanesEnabled !== false} onChange={(v) => save({ shellPanesEnabled: v })} label={tr("シェル・エディタのペイン", "Shell and editor panes")} hint={tr("ペインを閉じるとシェルも終了します", "Closing a pane also ends its shell")} />
    </Card>
  );
}

function DataSettings() {
  const toast = useUi((s) => s.toast);
  const { s, save } = useSettings();
  const backups = useQuery(["backups"], () => call<any[]>("backup_list"), []);
  const [restore, setRestore] = useState<any>(null);
  const prune = async () => {
    if (!(await askConfirm({ title: tr("期間を過ぎたデータを消しますか？", "Delete data past its retention period?"), message: tr("消したデータは元に戻せません。", "Deleted data can't be recovered."), label: tr("消す", "Delete") }))) return;
    try {
      const r = await call<any>("retention_run");
      toast("info", tr(`整理 ${r.observations}件`, `Cleaned up ${plural(r.observations, "observation")}`));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  if (!s) return <Loading />;
  return (
    <div className="settings-cols">
      <Card
        title={<Hint text={tr("データはこのMacの中に、暗号化せずに保存します。端末の全出力・プロンプトの本文・API応答の本文は保存しません", "Data is stored unencrypted on this Mac. Full terminal output, prompt text, and API response text aren't saved")}>{tr("保持期間", "Retention")}</Hint>}
        actions={
          <Button size="sm" title={tr("期間を過ぎたデータを今すぐ消します", "Deletes data past its retention period now")} onClick={prune}>
            {tr("整理", "Clean up")}
          </Button>
        }
      >
        <TextSetting label={tr("観測（日）", "Observations (days)")} hint={tr("消しても日別の集計は残ります", "Daily totals are kept even after deletion")} type="number" value={String(s.retentionRawDays)} onSave={(v) => save({ retentionRawDays: num(v) })} />
        <TextSetting label={tr("日別の集計（日）", "Daily totals (days)")} type="number" value={String(s.retentionDailyDays)} onSave={(v) => save({ retentionDailyDays: num(v) })} />
        <TextSetting label={tr("バックアップ（世代）", "Backups (generations)")} type="number" value={String(s.backupGenerations)} onSave={(v) => save({ backupGenerations: num(v) })} />
      </Card>
      <Card
        title={<Hint text={tr("登録した既存のファイルは含みません", "Doesn't include existing files you registered")}>{tr("バックアップ", "Backups")}</Hint>}
        actions={
          <Button size="sm" onClick={() => call("backup_create", { label: tr("手動", "Manual") }).then(() => toast("success", tr("作成しました", "Created"))).catch((e) => toast("error", errorMessage(e)))} busyLabel={tr("作成中…", "Creating…")}>
            {tr("作成", "Create")}
          </Button>
        }
      >
        <ErrorBox error={backups.error} />
        {(backups.data ?? []).length === 0 && <div className="dim">{tr("なし", "None")}</div>}
        {(backups.data ?? []).map((b) => (
          <div key={b.id} className="row small" style={{ padding: "4px 0", borderBottom: "1px solid var(--border-soft)" }}>
            <Pill>{({ manual: tr("手動", "Manual"), safety: tr("復元前", "Before restore"), pre_migration: tr("更新前", "Before update") } as any)[b.kind]}</Pill>
            <span className="mono grow ellipsis">{b.id}</span>
            <span className="dim">{b.manifest?.label}</span>
            {b.kind === "manual" && (
              <Button size="sm" onClick={() => setRestore(b)}>
                {tr("復元", "Restore")}
              </Button>
            )}
          </div>
        ))}
      </Card>
      {restore && (
        <Modal
          title={tr("復元", "Restore")}
          onClose={() => setRestore(null)}
          footer={
            <>
              <Button onClick={() => setRestore(null)}>{tr("キャンセル", "Cancel")}</Button>
              <Button
                variant="danger"
                onClick={() =>
                  call<any>("backup_restore", { backupId: restore.id })
                    .then((r) => {
                      toast("success", tr(`復元しました（元のデータ: ${r.safetyCopy}）`, `Restored (previous data: ${r.safetyCopy})`));
                      setRestore(null);
                    })
                    .catch((e) => toast("error", errorMessage(e)))
                }
              >
                {tr("復元", "Restore")}
              </Button>
            </>
          }
        >
          <KV items={[[tr("戻す先", "Restore to"), <span className="mono">{restore.id}</span>], [tr("作成", "Created"), restore.manifest?.createdAt ?? "—"]]} />
          <p className="dim small">{tr("今のデータは退避してから置き換えます", "Your current data is set aside before being replaced")}</p>
        </Modal>
      )}
    </div>
  );
}

function DiagSettings() {
  const toast = useUi((s) => s.toast);
  const mode = useUi((s) => s.mode);
  const d = useQuery(["agents", "diagnostics", "settings"], () => call<any>("diagnostics"), []);
  const [confirmMode, setConfirmMode] = useState(false);
  return (
    <div className="settings-cols">
      <Card title={<Hint text={tr("デモは架空のデータ（別のDB）を表示し、CLIは起動しません", "Demo shows sample data (a separate database) and doesn't start CLIs")}>{tr("モード", "Mode")}</Hint>}>
        <div className="row">{mode === "demo" ? <Pill tone="amber">{tr("デモ", "Demo")}</Pill> : <Pill tone="teal">{tr("実データ", "Real data")}</Pill>}<span className="spacer" />
        <Button onClick={() => setConfirmMode(true)}>{mode === "demo" ? tr("実データへ", "Switch to real data") : tr("デモへ", "Switch to demo")}</Button></div>
        {confirmMode && (
          <Modal
            title={tr("モードの切替", "Switch mode")}
            onClose={() => setConfirmMode(false)}
            footer={
              <>
                <Button onClick={() => setConfirmMode(false)}>{tr("キャンセル", "Cancel")}</Button>
                <Button variant="primary" onClick={() => call("app_set_mode", { mode: mode === "demo" ? "real" : "demo" }).catch((e) => toast("error", errorMessage(e)))}>
                  {tr("切替", "Switch")}
                </Button>
              </>
            }
          >
            <p>{tr("画面を再読み込みします。", "The screen will reload.")}</p>
          </Modal>
        )}
      </Card>
      <Card title={tr("診断", "Diagnostics")} actions={<Button size="sm" icon="refresh" title={tr("更新", "Refresh")} onClick={d.reload} />}>
        <ErrorBox error={d.error} />
        {d.data && (
          <KV
            items={[
              [tr("バージョン", "Version"), d.data.appVersion],
              [tr("データ", "Data"), <span className="mono small">{d.data.dataDir}</span>],
              ["DB", <span className="small">{tr(<>v{d.data.db.schemaVersion}・{d.data.db.fts5 ? "FTS5" : "LIKE"}・暗号化なし</>, <>v{d.data.db.schemaVersion} · {d.data.db.fts5 ? "FTS5" : "LIKE"} · not encrypted</>)}</span>],
              [tr("受信口", "Receiver"), d.data.ingest.running ? <span className="mono small">{d.data.ingest.baseUrl}</span> : mode === "demo" ? <span className="dim">—</span> : <Pill tone="red">{tr("停止", "Stopped")}</Pill>],
              ["bridge", d.data.bridge.exists ? <span className="mono small">{d.data.bridge.path}</span> : <Pill tone="red">{tr("なし", "Missing")}</Pill>],
              ["git", d.data.git ?? <Pill tone="red">{tr("なし", "Missing")}</Pill>],
              [tr("稼働中", "Running"), d.data.liveRuns],
            ]}
          />
        )}
      </Card>
      {d.data && (
        <>
          <Card title={<Hint text={tr("読み取りだけで、書き換えません", "Read only; never rewritten")}>{tr("Claude Codeの設定", "Claude Code settings")}</Hint>}>
            {d.data.claudeSettingsLayers.map((l: any) => (
              <div key={l.path} className="small" style={{ marginBottom: 6 }}>
                <b>{l.label}</b> <span className="mono dim">{l.path}</span> {!l.exists && <Pill>{tr("なし", "None")}</Pill>}
                {l.error && <div className="notice notice-amber">{l.error}</div>}
                {l.exists && (
                  <div className="dim">
                    {tr(<>hooks: {l.hookEvents.map(([e, n]: [string, number]) => `${e}(${n})`).join(", ") || "なし"}・status line: {l.hasStatusLine ? "あり" : "なし"}・OTel env: {l.otelEnvKeys.join(", ") || "なし"}</>, <>hooks: {l.hookEvents.map(([e, n]: [string, number]) => `${e}(${n})`).join(", ") || "none"} · status line: {l.hasStatusLine ? "set" : "none"} · OTel env: {l.otelEnvKeys.join(", ") || "none"}</>)}
                  </div>
                )}
              </div>
            ))}
          </Card>
          <Card title={tr("受信", "Received")}>
            <div className="small">
              {Object.entries(d.data.ingestStats ?? {}).length === 0 && <div className="dim">{tr("なし", "None")}</div>}
              {Object.entries(d.data.ingestStats ?? {}).map(([k, v]: [string, any]) => (
                <div key={k} className="mono small">
                  {k === "_rejected" ? tr("拒否", "Rejected") : k}: {Object.entries(v).map(([a, b]) => `${a}=${b}`).join(" ")}
                </div>
              ))}
            </div>
            <h3 style={{ margin: "8px 0" }}>{tr("隔離したイベント", "Quarantined events")}</h3>
            {(d.data.quarantine ?? []).length === 0 ? (
              <div className="dim small">{tr("なし", "None")}</div>
            ) : (
              d.data.quarantine.map((q: any) => (
                <div key={q.id} className="small">
                  {fmtTime(q.receivedAt)} {q.channel ?? ""} {q.reason}
                </div>
              ))
            )}
          </Card>
        </>
      )}
    </div>
  );
}

/** 課題の取得元（DEC-20261127-start-from-issue/DEC-20261127-issues-in-app） */
function AiWorkSettings({ s, save }: { s: any; save: (patch: any) => Promise<boolean> }) {
  const toast = useUi((x) => x.toast);
  const src = useQuery(["settings", "agents"], () => call<any>("ai_work_sources"), []);
  const d = src.data;
  const SRC: Record<string, string> = { env: tr("環境変数", "environment variable"), shell: tr("シェル", "shell"), settings: tr("設定", "Settings") };
  return (
    <Card
      title={<Hint text={tr("課題は読むだけで更新しません。APIキーは保存しません", "Issues are read, never updated. API keys aren't saved")}>{tr("課題", "Issues")}</Hint>}
      actions={
        d && !d.backlog?.keyAvailable ? (
          <Button
            size="sm"
            title={tr("ログインシェルの設定から BACKLOG_API_KEY・BACKLOG_SPACE を読みます。値はアプリの実行中だけ使い、保存しません", "Reads BACKLOG_API_KEY and BACKLOG_SPACE from your login shell settings. The values are used only while the app runs and aren't saved")}
            onClick={async () => {
              try {
                const r = await call<any>("ai_work_load_shell_env");
                toast(r.found?.BACKLOG_API_KEY ? "success" : "info", r.found?.BACKLOG_API_KEY ? tr("読み込みました", "Loaded") : tr("BACKLOG_API_KEY なし", "No BACKLOG_API_KEY"));
                src.reload();
              } catch (e) {
                toast("error", errorMessage(e));
              }
            }}
          >
            {tr("読み込む", "Load")}
          </Button>
        ) : undefined
      }
    >
      <KV
        items={[
          ["GitHub", d ? (d.github?.available ? <Pill tone="teal" title={d.github.path}>gh</Pill> : <span className="amber">{d.github?.reason}</span>) : "—"],
          [tr("Backlog APIキー", "Backlog API key"), d ? (d.backlog?.keyAvailable ? <Pill tone="teal">{SRC[d.backlog.keySource] ?? tr("あり", "Set")}</Pill> : <Pill title={tr("環境変数 BACKLOG_API_KEY", "Environment variable BACKLOG_API_KEY")}>{tr("なし", "None")}</Pill>) : "—"],
        ]}
      />
      <TextSetting
        label={tr("Backlogのスペース", "Backlog space")}
        hint={d?.backlog?.space ? tr(`${d.backlog.space}（${SRC[d.backlog.spaceSource] ?? ""}）`, `${d.backlog.space} (${SRC[d.backlog.spaceSource] ?? ""})`) : tr("空なら環境変数 BACKLOG_SPACE", "Uses the environment variable BACKLOG_SPACE if empty")}
        placeholder="example.backlog.jp"
        value={s.backlogSpace ?? ""}
        onSave={async (v) => {
          const ok = await save({ backlogSpace: v.trim() });
          src.reload();
          return ok;
        }}
      />
    </Card>
  );
}
