// S07 エージェント（内部名はプロファイル）：名前・振る舞い（役割の指示。AGENT.md相当）・CLI・モデル・追加引数・連携。
// 「誰がやるか」（働き方・話し方）を決めて起動時に選ぶ。プロジェクトの決まり・スキルはリポジトリから読み、エージェントに持たせるのは例外（DEC-20261219-agents-behavior-knowledge-project）。役割の指示はそのセッションだけに渡し、リポジトリへ書き込まない（DEC-20261127-agent-role-instructions）。
// 保存時に不明なフラグと対象CLI差分を表示。
import { PermissionNotes, splitIssues } from "../../shared/PermissionNotes";
import { useEffect, useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { useUi } from "../../app/navigation/store";
import { askConfirm, askDiscard } from "../../shared/confirm";
import { sameFields, useDrafts, useViewState } from "../../shared/drafts";
import { ResolvedTable } from "./resolved";
import { AVAIL_TONE } from "../library/skills/availability";
import { Button, Card, Empty, ErrorBox, Field, Hint, Loading, Markdown, Pill, StatusDot, Tabs, Toggle } from "../../shared/ui";
import { PageHead } from "../../app/window/PageHead";
import { ADAPTER, KNOWLEDGE_KIND, effectiveActivity, fmtDuration, fmtRelative, fmtTime, fmtTokens, projectColor, sessionName, tokenTotal } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { INTEGRATION_HINT, INTEGRATION_LABEL, INTEGRATION_SCOPE } from "../../shared/integration";
import { autocompactChoices, autocompactLabel } from "../context/autocompact";
import { cliContexts, NEW_AGENT_CLI_CONTEXT } from "../context/cliContext";
import { applyBehavior, behaviors, canApplyBehavior } from "./behaviors";

const EMPTY = {
  adapter: "claude_code",
  model: null,
  extraArgv: [],
  knowledgeIds: [],
  skillIds: [],
  toolIds: [],
  workingDirectoryPolicy: "ask",
  integrationSettings: { activityEvents: true, statusline: true, telemetry: true, statuslineMode: "wrap" },
  secretReferences: [],
  notes: null,
  instructions: "",
  icon: "",
  summary: "",
  cliContext: NEW_AGENT_CLI_CONTEXT as string,
};

/** アイコンの候補（自由入力もできる）。タブや yoke-cli でも文字のまま出すので、絵文字1つで表せるものにする */
const iconChoices = (): { icon: string; label: string }[] => [
  { icon: "🍓", label: tr("イチゴ", "Strawberry") },
  { icon: "🍑", label: tr("モモ", "Peach") },
  { icon: "🍒", label: tr("サクランボ", "Cherries") },
  { icon: "🍎", label: tr("リンゴ", "Apple") },
  { icon: "🍊", label: tr("ミカン", "Tangerine") },
  { icon: "🍋", label: tr("レモン", "Lemon") },
  { icon: "🍉", label: tr("スイカ", "Watermelon") },
  { icon: "🥝", label: tr("キウイ", "Kiwi") },
  { icon: "🍙", label: tr("おにぎり", "Rice ball") },
  { icon: "🍣", label: tr("すし", "Sushi") },
  { icon: "🍤", label: tr("エビフライ", "Fried shrimp") },
  { icon: "🥟", label: tr("ギョーザ", "Dumpling") },
  { icon: "🍞", label: tr("食パン", "Bread") },
  { icon: "🥐", label: tr("クロワッサン", "Croissant") },
  { icon: "🥞", label: tr("パンケーキ", "Pancakes") },
  { icon: "🍡", label: tr("だんご", "Dango") },
  { icon: "🍩", label: tr("ドーナツ", "Donut") },
  { icon: "🍪", label: tr("クッキー", "Cookie") },
  { icon: "🧁", label: tr("カップケーキ", "Cupcake") },
  { icon: "🍰", label: tr("ショートケーキ", "Shortcake") },
  { icon: "🍮", label: tr("プリン", "Custard") },
  { icon: "🍦", label: tr("ソフトクリーム", "Soft serve") },
  { icon: "🍭", label: tr("キャンディ", "Candy") },
  { icon: "🧋", label: tr("タピオカ", "Bubble tea") },
];
const ICON_MAX = 8;
const SUMMARY_MAX = 100;

/** 役割の指示の上限（バックエンドの INSTRUCTIONS_MAX と同じ） */
const INSTRUCTIONS_MAX = 20000;

const instructionsPlaceholder = () => tr(`例：
あなたはこのプロジェクトのレビュー専用AIです。
- 差分だけを読み、コードは書き換えない
- 指摘は「重大度・場所・理由・直し方」で書く
- 確信がないものは「要確認」と書く`, `Example:\nYou are a review-only AI for this project.\n- Read only the diff and never rewrite code\n- Write each finding as severity, location, reason, and fix\n- Mark anything you are unsure of as “Needs confirmation”`);

export function Agents() {
  const [showArchived, setShowArchived] = useViewState("profiles.archived", false);
  const list = useQuery(["profiles"], () => call<any[]>("profile_list", { includeArchived: showArchived }), [showArchived]);
  const [sel, setSel] = useViewState<string | "new" | null>("profiles.sel", null);
  const drafts = useDrafts((s) => s.drafts);
  const toast = useUi((s) => s.toast);
  // 同梱のひな形（yoke-cli で yoke を操作するエージェント）を新規作成の下書きに入れる。保存は通常の作成と同じ
  const fromTemplate = () =>
    call<{ name: string; config: any }>("profile_template")
      .then((t) => {
        const value: PForm = { name: t.name, cfg: { ...EMPTY, ...t.config, instructions: t.config.instructions ?? "", icon: t.config.icon ?? "", summary: t.config.summary ?? "" }, argvText: (t.config.extraArgv ?? []).join("\n") };
        useDrafts.getState().put("profile:new", { value, baseRevision: null, baseHash: null, label: t.name, screen: "profiles" });
        setSel("new");
      })
      .catch((e) => toast("error", errorMessage(e)));
  return (
    <div className="content">
      <PageHead>
        <h1 className="sr-only">{tr("エージェント", "Agents")}</h1>
        <label className="toggle small">
          <input type="checkbox" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} /> {tr("アーカイブ済み", "Archived")}
        </label>
        {!drafts["profile:new"] && (
          <Button onClick={fromTemplate} title={tr("yoke-cli で yoke のセッション・タスクを操作する Claude Code のエージェント。内容を確認してから保存します", "A Claude Code agent that operates yoke's sessions and tasks with yoke-cli. Review it before saving")}>
            {tr("ひな形", "Template")}
          </Button>
        )}
        <Button variant="primary" icon="plus" onClick={() => setSel("new")}>
          {drafts["profile:new"] ? tr("作成中", "Draft") : tr("作成", "Create")}
        </Button>
      </PageHead>
      <div className="grid" style={{ gridTemplateColumns: "280px minmax(0,1fr)" }}>
        <div>
          <ErrorBox error={list.error} onRetry={list.reload} />
          {list.data && list.data.length === 0 && <Empty title={tr("なし", "None")} />}
          <div className="listing">
            {(list.data ?? []).map((p) => (
              <div key={p.id} className={`list-item ${sel === p.id ? "on" : ""} ${p.archivedAt ? "dim" : ""}`} onClick={() => setSel(p.id)}>
                <div className="row">
                  <span className="agent-icon" aria-hidden="true">{p.config.icon?.trim() || "·"}</span>
                  <b className="grow ellipsis">{p.name}</b>
                  {p.archivedAt && <Pill tone="muted">{tr("アーカイブ済み", "Archived")}</Pill>}
                  {drafts[`profile:${p.id}`] && <Pill tone="amber" title={tr("未保存の編集があります", "You have unsaved changes")}>{tr("未保存", "Unsaved")}</Pill>}
                </div>
                {p.config.summary?.trim() && <div className="small dim ellipsis">{p.config.summary}</div>}
                <div className="row small">
                  <span className="dim">{ADAPTER[p.config.adapter]}</span>
                  {p.config.model && <span className="dim">{p.config.model}</span>}
                  <span className="dim" title={p.lastStartedAt ? tr(`最後の起動: ${fmtTime(p.lastStartedAt)}`, `Last launched: ${fmtTime(p.lastStartedAt)}`) : tr("まだ起動していません", "Not launched yet")}>
                    {p.lastStartedAt ? `${fmtRelative(p.lastStartedAt)} ×${p.runCount ?? 0}` : ""}
                  </span>
                </div>
              </div>
            ))}
          </div>
        </div>
        <div>{sel ? <AgentDetail key={sel} id={sel === "new" ? null : sel} onSaved={(id) => setSel(id)} onArchived={() => setSel(null)} /> : (list.data ?? []).length > 0 ? <Empty title={tr("未選択", "Nothing selected")} /> : null}</div>
      </div>
    </div>
  );
}

/** エージェントの詳細：設定と経歴（このエージェントで起動した履歴）。 */
function AgentDetail({ id, onSaved, onArchived }: { id: string | null; onSaved: (id: string) => void; onArchived: () => void }) {
  const [tab, setTab] = useViewState<"settings" | "history">(`profiles.tab`, "settings");
  if (!id) return <ProfileEditor id={null} onSaved={onSaved} onArchived={onArchived} />;
  return (
    <div className="col">
      <Tabs
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "settings", label: tr("設定", "Settings") },
          { id: "history", label: tr("履歴", "History") },
        ]}
      />
      {tab === "settings" ? <ProfileEditor id={id} onSaved={onSaved} onArchived={onArchived} /> : <AgentHistory id={id} />}
    </div>
  );
}

type PForm = { name: string; cfg: any; argvText: string };

/** 直近の起動で呼ばれた回数（DEC-20261205-unused-skill-notice）。持っていた起動がなければ出さない。3回以上の起動で0回なら「未使用」 */
function UsageMark({ u }: { u: any }) {
  if (!u || u.launches === 0) return null;
  const title = tr(`このエージェントで持っていた直近${u.launches}回の起動のうち、呼ばれたのは${u.invocations}回。外すと、名前と説明の分の文脈が減ります`, `Invoked ${u.invocations} times in the last ${u.launches} launches that had it. Removing it saves the context its name and description use`);
  return u.unused ? (
    <Pill tone="amber" title={title}>
      {tr("未使用", "Unused")}
    </Pill>
  ) : (
    <span className="dim small nowrap" title={title}>
      {u.invocations}/{u.launches}
    </span>
  );
}

function sameForm(a: PForm | null | undefined, b: PForm | null | undefined): boolean {
  if (!a || !b) return a === b;
  return a.name === b.name && a.argvText === b.argvText && sameFields(a.cfg, b.cfg);
}

function ProfileEditor({ id, onSaved, onArchived }: { id: string | null; onSaved: (id: string) => void; onArchived: () => void }) {
  const toast = useUi((s) => s.toast);
  const navigate = useUi((s) => s.navigate);
  const q = useQuery(["profiles"], () => (id ? call<any>("profile_get", { id }) : Promise.resolve(null)), [id]);
  const knowledge = useQuery(["knowledge"], () => call<any[]>("knowledge_list", { filter: {} }), []);
  const skills = useQuery(["skills"], () => call<any[]>("skill_list", { filter: {} }), []);
  const tools = useQuery(["tools"], () => call<any[]>("tool_list", { filter: {} }), []);
  // 設定のモデルの既定（DEC-20261128-default-model）。空欄のときに起動時に使われるモデルを示す
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  // スキル・必要なときだけの知識が、直近の起動で呼ばれた回数（DEC-20261205-unused-skill-notice）
  const usage = useQuery(["skills", "runs"], () => (id ? call<any>("agent_usage", { id }) : Promise.resolve(null)), [id]);
  const usageOf = (list: "skills" | "knowledge", itemId: string) => (usage.data?.[list] ?? []).find((u: any) => u.id === itemId);
  const [check, setCheck] = useState<any>(null);
  const [err, setErr] = useState<unknown>(null);
  // 知識の欄の開閉。触るまでは、選んだものがあれば開いておく
  const [ownOpen, setOwnOpen] = useState<boolean | null>(null);
  // 編集内容は画面を移動しても残す（保存・破棄するまで）
  const draftKey = `profile:${id ?? "new"}`;
  const draft = useDrafts((s) => s.drafts[draftKey]);
  const putDraft = useDrafts((s) => s.put);
  const dropDraft = useDrafts((s) => s.drop);
  const loaded: PForm | null = id === null ? { name: "", cfg: EMPTY, argvText: "" } : q.data ? { name: q.data.name, cfg: { ...q.data.config, toolIds: q.data.config.toolIds ?? [], instructions: q.data.config.instructions ?? "", icon: q.data.config.icon ?? "", summary: q.data.config.summary ?? "" }, argvText: (q.data.config.extraArgv ?? []).join("\n") } : null;
  const form: PForm | null = (draft?.value as PForm | undefined) ?? loaded;
  const stale = !!draft && !!q.data && draft.baseRevision !== q.data.revision;
  const dirty = !!draft && !sameForm(draft.value, loaded);
  useEffect(() => {
    if (draft && loaded && !stale && sameForm(draft.value, loaded)) dropDraft(draftKey);
  });
  if (q.error) return <ErrorBox error={q.error} />;
  if (!form) return <Loading />;
  const { name, cfg, argvText } = form;
  const update = (next: PForm) => {
    setCheck(null);
    if (sameForm(next, loaded) && !stale) return dropDraft(draftKey);
    putDraft(draftKey, { value: next, baseRevision: draft ? draft.baseRevision : (q.data?.revision ?? null), baseHash: null, label: next.name.trim() || tr("新しいエージェント", "New agent"), screen: "profiles" });
  };
  const setName = (v: string) => update({ ...form, name: v });
  const setArgvText = (v: string) => update({ ...form, argvText: v });
  const full = () => ({ ...cfg, model: cfg.model || null, instructions: cfg.instructions?.trim() ? cfg.instructions : null, icon: cfg.icon?.trim() || null, summary: cfg.summary?.trim() || null, extraArgv: argvText.split("\n").map((s) => s.trim()).filter(Boolean) });
  const set = (patch: any) => update({ ...form, cfg: { ...cfg, ...patch } });
  const defaultModel: string = ((cfg.adapter === "codex" ? settings.data?.defaultModelCodex : settings.data?.defaultModelClaude) ?? "").trim();
  // 選択したスキルが、このエージェントのCLIから実際に使える状態か（一覧の判定。詳細はスキル画面）
  const availKey = cfg.adapter === "codex" ? "codex" : "claudeCode";
  const selectedSkills = (skills.data ?? []).filter((s) => cfg.skillIds.includes(s.id));
  // Claude Code は起動時にそのセッションだけへ読み込むので配置は要らない（DEC-20261128-agent-skills-per-session）。Codex は配置で使う
  const loadsAtLaunch = cfg.adapter === "claude_code";
  const notDeployed = loadsAtLaunch ? [] : selectedSkills.filter((s) => !["deployed", "read_confirmed"].includes(s.availability?.[availKey]?.state));
  const openSkill = (skillId: string) => {
    useDrafts.getState().setView("skills.sel", skillId);
    navigate({ screen: "skills" });
  };
  // 起動や自動化に使えなくなるので、戻せても確認する（DEC-20261130-confirm-destructive-actions・DEC-20261130-restore-archived-agents）
  const archive = async () => {
    const ok = await askConfirm({
      title: tr(`「${q.data?.name ?? name}」をアーカイブしますか？`, `Archive “${q.data?.name ?? name}”?`),
      message: tr(`一覧から外れ、起動や自動化に使えなくなります。「アーカイブ済み」から戻せます。\n稼働中のセッションとこれまでの履歴は残ります。${dirty ? "\n未保存の編集は失われます。" : ""}`, `It's removed from the list and can't be used for launches or automations. You can restore it from Archived.\nRunning sessions and past history are kept.${dirty ? "\nUnsaved changes will be lost." : ""}`),
      label: tr("アーカイブ", "Archive"),
    });
    if (!ok) return;
    try {
      await call("profile_archive", { id });
      dropDraft(draftKey);
      toast("info", tr(`「${q.data?.name ?? name}」をアーカイブしました（「アーカイブ済み」から戻せます）`, `Archived “${q.data?.name ?? name}” (restore it from Archived)`));
      onArchived();
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const restore = async () => {
    try {
      const r = await call<any>("profile_restore", { id });
      toast("success", tr(`「${r.name}」を戻しました${r.sameName ? "（同じ名前のエージェントがあります）" : ""}`, `Restored “${r.name}”${r.sameName ? " (another agent has the same name)" : ""}`));
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const integ = cfg.integrationSettings;
  const ownCount = cfg.knowledgeIds.length + cfg.skillIds.length + cfg.toolIds.length;
  const identity = { name, icon: cfg.icon ?? "", summary: cfg.summary ?? "", instructions: cfg.instructions ?? "" };
  return (
    <Card title={id ? `${q.data?.config?.icon ? `${q.data.config.icon} ` : ""}${q.data?.name ?? ""}` : tr("新しいエージェント", "New agent")} actions={id ? <>{q.data?.archivedAt && <Pill tone="muted" title={fmtTime(q.data.archivedAt)}>{tr("アーカイブ済み", "Archived")}</Pill>} <Pill>r{q.data?.revision ?? ""}</Pill></> : undefined}>
      <ErrorBox error={err} />
      {stale && (
        <div className="notice notice-amber small" style={{ marginBottom: 8 }}>
          {tr(<>別の画面で更新（r{draft?.baseRevision} → r{q.data?.revision}）</>, <>Updated elsewhere (r{draft?.baseRevision} → r{q.data?.revision})</>)}
        </div>
      )}
      {!id && (
        <Field group label={tr("振る舞いの例", "Example behaviors")} hint={tr("名前と指示の欄に入れます。自由に直してから保存してください。書いた指示は上書きしません", "Fills in the name and instructions. Edit them freely before saving. Instructions you've written aren't overwritten")}>
          <div className="row row-wrap">
            {behaviors().map((b) => (
              <Button
                key={b.name}
                size="sm"
                title={b.summary}
                disabled={!canApplyBehavior(identity)}
                onClick={() => {
                  const { name: n, ...rest } = applyBehavior(identity, b);
                  update({ ...form, name: n, cfg: { ...cfg, ...rest } });
                }}
              >
                {b.icon} {b.name}
              </Button>
            ))}
          </div>
        </Field>
      )}
      <div className="agent-identity">
        <Field label={tr("アイコン", "Icon")}>
          <input className="agent-icon-input" value={cfg.icon ?? ""} maxLength={ICON_MAX} onChange={(e) => set({ icon: e.target.value })} placeholder="🍙" aria-label={tr("アイコン", "Icon")} />
        </Field>
        <Field label={tr("名前", "Name")}>
          <input value={name} onChange={(e) => setName(e.target.value)} placeholder={tr("レビュー担当", "Reviewer")} />
        </Field>
        <Field label={tr("概要", "Summary")}>
          <input value={cfg.summary ?? ""} maxLength={SUMMARY_MAX} onChange={(e) => set({ summary: e.target.value })} placeholder={tr("差分のレビュー", "Reviews diffs")} />
        </Field>
      </div>
      <div className="agent-icon-choices" role="group" aria-label={tr("アイコンの候補", "Icon suggestions")}>
        {iconChoices().map(({ icon, label }) => (
          <button key={icon} type="button" className={`iconbtn ${cfg.icon === icon ? "on" : ""}`} onClick={() => set({ icon })} title={label} aria-label={tr(`アイコンを${label}にする`, `Set the icon to ${label}`)} aria-pressed={cfg.icon === icon}>
            {icon}
          </button>
        ))}
      </div>
      <InstructionsField value={cfg.instructions ?? ""} adapter={cfg.adapter} onChange={(v) => set({ instructions: v })} />
      <div className="grid grid-2">
        <Field label="CLI">
          <select value={cfg.adapter} onChange={(e) => set({ adapter: e.target.value })}>
            <option value="claude_code">Claude Code</option>
            <option value="codex">Codex</option>
          </select>
        </Field>
        <Field label={tr("モデル", "Model")}>
          <input value={cfg.model ?? ""} onChange={(e) => set({ model: e.target.value })} placeholder={defaultModel || tr("CLIの既定", "CLI default")} />
        </Field>
      </div>
      <Field label={tr("追加の引数", "Additional arguments")} hint={tr("1行に1つ。秘密の値は保存できません", "One per line. Secret values can't be saved")}>
        <textarea rows={3} value={argvText} onChange={(e) => { setArgvText(e.target.value); setCheck(null); }} />
      </Field>
      <Field
        label={tr("読み込む文脈", "Context to load")}
        hint={cfg.adapter === "codex" ? tr("Codex は絞れません", "Can't be narrowed for Codex") : cliContexts().find((c) => c.value === (cfg.cliContext ?? "selected"))?.hint}
      >
        <select value={cfg.cliContext ?? "selected"} disabled={cfg.adapter === "codex"} onChange={(e) => set({ cliContext: e.target.value })}>
          {cliContexts().map((c) => (
            <option key={c.value} value={c.value}>
              {c.label}
            </option>
          ))}
        </select>
      </Field>
      {/* 自動で圧縮する量（DEC-20261205-auto-compact-threshold）。空は設定の既定、0 は CLI の既定 */}
      <Field
        label={tr("自動で圧縮する量", "Auto-compact at")}
        hint={cfg.adapter === "codex" ? tr("会話がこの量になると CLI が要約して続けます（model_auto_compact_token_limit）", "The CLI summarizes and continues when the conversation reaches this size (model_auto_compact_token_limit)") : tr("会話がこの量になると CLI が要約して続けます（--autocompact）。100万の窓でも早めに区切って、1回の応答を軽くします", "The CLI summarizes and continues when the conversation reaches this size (--autocompact). Even with a 1M window, this keeps each response lighter")}
      >
        <select
          value={cfg.autocompactTokens === null || cfg.autocompactTokens === undefined ? "" : String(cfg.autocompactTokens)}
          onChange={(e) => set({ autocompactTokens: e.target.value === "" ? undefined : Number(e.target.value) })}
        >
          <option value="">{tr(`設定の既定（${autocompactLabel(settings.data?.autocompactTokens)}）`, `Settings default (${autocompactLabel(settings.data?.autocompactTokens)})`)}</option>
          <option value="0">{autocompactLabel(0)}</option>
          {autocompactChoices(cfg.autocompactTokens).map((n) => (
            <option key={n} value={String(n)}>
              {autocompactLabel(n)}
            </option>
          ))}
        </select>
      </Field>
      {/* 「作業フォルダの選び方」は起動時に使われていなかったため外した（DEC-20261128-prune-weak-features）。値は互換のため保存データに残す */}
      {cfg.adapter === "claude_code" && (
        <details className="advanced">
          <summary>
            <Hint text={INTEGRATION_SCOPE.agent}>{tr("計測", "Measurement")}</Hint>
          </summary>
          <div className="col">
            <Toggle checked={integ.activityEvents} onChange={(v) => set({ integrationSettings: { ...integ, activityEvents: v } })} label={INTEGRATION_LABEL.activityEvents} hint={INTEGRATION_HINT.activityEvents} />
            <Toggle checked={integ.statusline} onChange={(v) => set({ integrationSettings: { ...integ, statusline: v } })} label={INTEGRATION_LABEL.statusline} hint={INTEGRATION_HINT.statusline} />
            <select value={integ.statuslineMode} onChange={(e) => set({ integrationSettings: { ...integ, statuslineMode: e.target.value } })}>
              <option value="wrap">{tr("既存の表示を残す", "Keep the existing status line")}</option>
              <option value="skip">{tr("既存があれば使わない", "Skip if one exists")}</option>
            </select>
            <Toggle checked={integ.telemetry} onChange={(v) => set({ integrationSettings: { ...integ, telemetry: v } })} label={INTEGRATION_LABEL.telemetry} hint={INTEGRATION_HINT.telemetry} />
          </div>
        </details>
      )}
      {/* プロジェクトの決まりは CLAUDE.md・.claude/skills に置く。ここは担当が変わると外れてよいものだけ（DEC-20261219-agents-behavior-knowledge-project） */}
      <details className="advanced" open={ownOpen ?? ownCount > 0} onToggle={(e) => setOwnOpen(e.currentTarget.open)}>
        <summary>
          <Hint text={tr("このエージェントで起動したときだけ渡します。プロジェクトの決まりは CLAUDE.md、手順は .claude/skills、自分だけの決まりはライブラリのルールの「常に渡す」に置くと、どのエージェントでも効きます", "Passed only when you start with this agent. To apply to every agent, put project rules in CLAUDE.md, how-tos in .claude/skills, and rules of your own in the library with Always pass on")}>{tr("このエージェントだけに持たせる知識", "Knowledge only for this agent")}</Hint>
          {ownCount > 0 && <span className="dim">{tr(`（${ownCount}）`, ` (${ownCount})`)}</span>}
        </summary>
        <div className="grid grid-2">
          <Field group label={tr("ルール・メモリ", "Rules & memory")} hint={tr("起動時に渡します", "Passed at launch")}>
            <div className="listing" style={{ maxHeight: 180, overflow: "auto" }}>
              {(knowledge.data ?? []).map((k) => (
                <label key={k.id} className="toggle small">
                  <input type="checkbox" checked={cfg.knowledgeIds.includes(k.id)} onChange={(e) => set({ knowledgeIds: e.target.checked ? [...cfg.knowledgeIds, k.id] : cfg.knowledgeIds.filter((x: string) => x !== k.id) })} />
                  <span className="grow">
                    {k.title} <span className="dim">{KNOWLEDGE_KIND[k.kind]}</span>
                  </span>
                  <UsageMark u={usageOf("knowledge", k.id)} />
                </label>
              ))}
              {(knowledge.data ?? []).length === 0 && <span className="dim small">{tr("なし", "None")}</span>}
            </div>
          </Field>
          <div>
          <Field
            group
            label={tr("スキル", "Skills")}
            hint={loadsAtLaunch ? tr("起動時にこのセッションだけに読み込みます。選択外のスキルを禁止するものではありません", "Loaded for this session only at launch. Doesn't block skills you didn't select") : tr("配置したものを使います。選択外のスキルを禁止するものではありません", "Uses deployed skills. Doesn't block skills you didn't select")}
          >
            <div className="listing" style={{ maxHeight: 180, overflow: "auto" }}>
              {(skills.data ?? []).map((s) => {
                const av = s.availability?.[availKey];
                return (
                  <label key={s.id} className="toggle small">
                    <input type="checkbox" checked={cfg.skillIds.includes(s.id)} onChange={(e) => set({ skillIds: e.target.checked ? [...cfg.skillIds, s.id] : cfg.skillIds.filter((x: string) => x !== s.id) })} />
                    <span className="grow">{s.name}</span>
                    <UsageMark u={usageOf("skills", s.id)} />
                    {av && !loadsAtLaunch && <Pill tone={AVAIL_TONE[av.state]} title={av.detail}>{av.label}</Pill>}
                  </label>
                );
              })}
              {(skills.data ?? []).length === 0 && <span className="dim small">{tr("なし", "None")}</span>}
            </div>
          </Field>
          {notDeployed.length > 0 && (
            <div className="row field-actions">
              <Button size="sm" variant="ghost" icon="skill" onClick={() => openSkill(notDeployed[0].id)}>
                {tr(<>未配置 {notDeployed.length}</>, <>Not deployed {notDeployed.length}</>)}
              </Button>
            </div>
          )}
          </div>
          <Field group label={tr("ツール", "Tools")} hint={tr("名前・用途・呼び方・場所を起動時に渡します。実行の確認はCLIに任せます", "Passes the name, purpose, usage, and path at launch. The CLI asks before running them")}>
            <div className="listing" style={{ maxHeight: 180, overflow: "auto" }}>
              {(tools.data ?? []).map((t) => (
                <label key={t.id} className="toggle small">
                  <input type="checkbox" checked={cfg.toolIds.includes(t.id)} onChange={(e) => set({ toolIds: e.target.checked ? [...cfg.toolIds, t.id] : cfg.toolIds.filter((x: string) => x !== t.id) })} />
                  <span className="grow">{t.name}</span>
                  {!t.fileExists && <Pill tone="amber">{tr("ファイルなし", "File missing")}</Pill>}
                </label>
              ))}
              {(tools.data ?? []).length === 0 && <span className="dim small">{tr("なし", "None")}</span>}
            </div>
          </Field>
        </div>
      </details>
      <div className="row" style={{ marginTop: 10 }}>
        <Button onClick={() => call("profile_check", { config: full() }).then(setCheck).catch(setErr)}>{tr("検証", "Check")}</Button>
        <Button
          variant="primary"
          disabled={!name.trim()}
          onClick={async () => {
            setErr(null);
            try {
              // 編集開始時の版を条件にする（別の画面で更新されていれば競合として止める）
              const r = await call<any>("profile_save", { id, name, config: full(), expectedRevision: draft ? draft.baseRevision : (q.data?.revision ?? null) });
              dropDraft(draftKey);
              setCheck(r.check);
              toast("success", tr("保存しました（起動済みのセッションには影響しません）", "Saved (sessions already running aren't affected)"));
              onSaved(r.id);
            } catch (e) {
              setErr(e);
            }
          }}
        >
          {tr("保存", "Save")}
        </Button>
        {dirty && (
          <>
            <span className="small" style={{ color: "var(--amber)" }} title={tr("画面を移動しても残ります", "Kept when you switch screens")}>{tr("未保存", "Unsaved")}</span>
            <Button size="sm" variant="ghost" onClick={async () => { if (await askDiscard(name)) dropDraft(draftKey); }}>
              {tr("破棄", "Discard")}
            </Button>
          </>
        )}
        <div className="spacer" />
        {id &&
          (q.data?.archivedAt ? (
            <Button size="sm" onClick={restore}>
              {tr("戻す", "Restore")}
            </Button>
          ) : (
            <Button size="sm" variant="danger" onClick={archive}>
              {tr("アーカイブ", "Archive")}
            </Button>
          ))}
      </div>
      {check && (
        <div style={{ marginTop: 12 }}>
          {check.executable && (
            <div className="dim small">
              {tr(<>{check.executable.path}（{check.executable.version ?? "バージョン不明"}）</>, <>{check.executable.path} ({check.executable.version ?? "unknown version"})</>)}
            </div>
          )}
          <PermissionNotes notes={splitIssues(check.issues).permission} />
          {check.issues.filter((i: any) => i.category !== "permission").map((i: any, k: number) => (
            <div key={k} className={`notice small ${i.severity !== "info" ? "notice-amber" : ""}`}>
              {i.severity === "error" ? tr("エラー: ", "Error: ") : i.severity === "warning" ? tr("警告: ", "Warning: ") : ""}
              {i.message}
            </div>
          ))}
          {check.missing.map((m: string) => (
            <div key={m} className="notice notice-amber small">
              {m}
            </div>
          ))}
          <ResolvedTable
            items={check.resolved}
            skillsNote={tr(`${ADAPTER[cfg.adapter]}で利用可 ${selectedSkills.length - notDeployed.length}/${selectedSkills.length}件${notDeployed.length ? `（未配置など: ${notDeployed.map((s: any) => s.name).join("、")}）` : ""}`, `${selectedSkills.length - notDeployed.length}/${selectedSkills.length} available in ${ADAPTER[cfg.adapter]}${notDeployed.length ? ` (not deployed, etc.: ${notDeployed.map((s: any) => s.name).join(", ")})` : ""}`)}
          />
        </div>
      )}
      {id && q.data?.history && (
        <div style={{ marginTop: 12 }}>
          <h3><Hint text={tr("編集しても過去のセッションは変わりません", "Editing doesn't change past sessions")}>{tr("版", "Revisions")}</Hint></h3>
          {q.data.history.map((h: any) => (
            <div key={h.revision} className="small">
              {tr(<>r{h.revision}・{h.name}・{fmtTime(h.createdAt)}</>, <>r{h.revision} · {h.name} · {fmtTime(h.createdAt)}</>)}
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}

/** 役割の指示（AGENT.md相当）。編集とプレビューを切り替える。プレビューはHTMLを解釈しない安全なMarkdown表示。 */
function InstructionsField({ value, adapter, onChange }: { value: string; adapter: string; onChange: (v: string) => void }) {
  const [preview, setPreview] = useState(false);
  const n = value.trim().length;
  const over = n > INSTRUCTIONS_MAX;
  const how = adapter === "codex" ? "-c developer_instructions" : "--append-system-prompt";
  return (
    <div className="field">
      <div className="row">
        <span className="field-label grow"><Hint text={tr(`働き方と話し方を書きます。プロジェクトの決まりは CLAUDE.md に置きます。起動時にそのセッションだけへ渡します（${how}）。リポジトリには書き込みません${adapter === "codex" ? "。Codexでの反映は実機未確認" : ""}`, `Describe how the agent works and talks. Keep project rules in CLAUDE.md. Passed at launch to that session only (${how}). Nothing is written to the repository${adapter === "codex" ? ". Not yet verified with Codex" : ""}`)}>{tr("振る舞い（役割の指示）", "Behavior (role instructions)")}</Hint></span>
        <span className={`small ${over ? "" : "dim"}`} style={over ? { color: "var(--red)" } : undefined}>
          {over ? `${n.toLocaleString()} / ${INSTRUCTIONS_MAX.toLocaleString()}` : ""}
        </span>
        <Button size="sm" variant="ghost" onClick={() => setPreview(!preview)}>
          {preview ? tr("編集", "Edit") : tr("プレビュー", "Preview")}
        </Button>
      </div>
      {preview ? (
        <div className="notice instructions-preview">{value.trim() ? <Markdown text={value} /> : <span className="dim">—</span>}</div>
      ) : (
        <textarea className="mono" rows={10} value={value} placeholder={instructionsPlaceholder()} onChange={(e) => onChange(e.target.value)} aria-label={tr("役割の指示", "Role instructions")} />
      )}
    </div>
  );
}

/**
 * 経歴：このエージェントで起動した実行の履歴（DEC-20261127-agent-icon-and-bio）。起動時の記録（snapshot）にあるエージェントのIDで集める。
 * トークンはrunごとに計測できた値だけを出し、合算しない（計測の有無がrunごとに違うため）。
 */
function AgentHistory({ id }: { id: string }) {
  const navigate = useUi((s) => s.navigate);
  const q = useQuery(["profiles", "runs", "sessions"], () => call<any>("profile_get", { id }), [id]);
  const runs = useQuery(["runs", "sessions", "usage", "tasks"], () => call<any[]>("session_list", { filter: { profileId: id, limit: 300 } }), [id]);
  const st = q.data?.stats;
  const rows = [...(runs.data ?? [])].sort((a, b) => String(b.startedAt ?? "").localeCompare(String(a.startedAt ?? "")));
  return (
    <Card title={`${q.data?.config?.icon ? `${q.data.config.icon} ` : ""}${q.data?.name ?? ""}`}>
      <ErrorBox error={q.error ?? runs.error} onRetry={() => { q.reload(); runs.reload(); }} />
      {q.data?.config?.summary && <p className="muted" style={{ marginTop: 0 }}>{q.data.config.summary}</p>}
      {st && (
        <div className="agent-stats">
          <div><b>{st.runs}</b><span className="dim small">{tr("起動", "Launches")}</span></div>
          <div><b>{st.tasks}</b><span className="dim small">{tr("タスク", "Tasks")}</span></div>
          <div><b>{st.sessions}</b><span className="dim small">{tr("セッション", "Sessions")}</span></div>
          <div><b>{st.live}</b><span className="dim small">{tr("稼働中", "Running")}</span></div>
          <div className="small dim" title={st.firstStartedAt ? fmtTime(st.firstStartedAt) : ""}>
            {st.lastStartedAt && fmtRelative(st.lastStartedAt)}
          </div>
        </div>
      )}
      {!runs.data && !runs.error && <Loading />}
      {runs.data && rows.length === 0 && <Empty title={tr("履歴なし", "No history")} />}
      {rows.length > 0 && (
        <table className="tbl">
          <thead>
            <tr>
              <th>{tr("起動", "Launched")}</th>
              <th>{tr("名前", "Name")}</th>
              <th>{tr("プロジェクト", "Project")}</th>
              <th>CLI</th>
              <th>{tr("状態", "Status")}</th>
              <th>{tr("経過", "Elapsed")}</th>
              <th className="num" title={tr("トークンを受け取れたセッションだけ（計測の「トークン・推定費用」がオンのとき。OpenTelemetry）。合算はしません", "Only sessions whose tokens were received (when “Tokens and estimated cost” measurement is on; OpenTelemetry). Not added up")}>{tr("トークン", "Tokens")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const a = effectiveActivity(r.processState, r.activityState);
              const total = tokenTotal(r.usage?.tokens);
              return (
                <tr key={r.runId} className="click" onClick={() => navigate({ screen: "session", id: r.runId })} title={tr("クリックでワークスペースに開く", "Click to open in the workspace")}>
                  <td className="dim nowrap" title={fmtTime(r.startedAt)}>{fmtRelative(r.startedAt)}</td>
                  <td style={{ maxWidth: 260 }}>
                    <div className="ellipsis">{sessionName(r)}</div>
                    {r.sessionTitle && <div className="ellipsis dim small">{r.taskTitle}</div>}
                    {r.parentRunId && <div className="ellipsis dim small" title={tr("yoke-cli で別のセッションから起動されました", "Started from another session with yoke-cli")}>← {r.parentLabel ?? tr("セッション", "session")}</div>}
                  </td>
                  <td style={{ maxWidth: 200 }}>
                    <div className="ellipsis">
                      <span className="proj-chip" style={{ background: projectColor(r.projectId) }} aria-hidden="true" /> {r.projectName}
                    </div>
                    {r.branch && <div className="ellipsis dim small">{r.branch}</div>}
                  </td>
                  <td>
                    {ADAPTER[r.adapter]}
                    <div className="dim small">{r.modelLabel ?? "—"}</div>
                  </td>
                  <td>
                    <span className="row">
                      <StatusDot tone={r.openApprovals > 0 ? "amber" : a.tone} />
                      {r.openApprovals > 0 ? tr("承認待ち", "Needs approval") : a.label}
                    </span>
                  </td>
                  <td className="dim nowrap">{fmtDuration(r.startedAt, r.endedAt)}</td>
                  <td className="num" title={r.usage?.reason ?? ""}>
                    {total !== null ? fmtTokens(total) : r.usage?.status === "partial" ? <Pill tone="amber">{tr("一部", "Partial")}</Pill> : <span className="dim">—</span>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {rows.length >= 300 && <div className="dim small">{tr("直近300件", "Latest 300")}</div>}
    </Card>
  );
}
