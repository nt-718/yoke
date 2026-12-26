// セッションのペインの見出しの下：このセッションが従っているもの（DEC-20261212-show-effective-instructions）。
// 1行に「今」と残りの件数（作業の計画。DEC-20261212-live-work-plan）か「今やること」（作業フォルダの TASK.md）と、知識・スキル・指示ファイルの件数。
// 押すと一覧を開く。読むだけ。
import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { call } from "../../../shared/api/ipc";
import { useQuery } from "../../../shared/api/useQuery";
import { Card, KV, Modal, Pill } from "../../../shared/ui";
import { tr } from "../../../shared/i18n";
import { ExecutionLink } from "../../executions/ExecutionPanel";
import { layerLabel } from "../../context/knowledgeSummary";
import { countsLabel, focusText, planLine, type Guidance } from "./guidance";

/** 計画と TASK.md は yoke の外で書き換わる（通知が来ない）ので、この間隔で読み直す */
const REFRESH_MS = 10_000;

export function RunGuidance({ runId, title }: { runId: string; title: string }) {
  const [open, setOpen] = useState(false);
  const q = useQuery(["runs", "knowledge", "profiles"], () => call<Guidance>("run_guidance", { runId }), [runId]);
  const reload = q.reload;
  useEffect(() => {
    const t = window.setInterval(reload, REFRESH_MS);
    return () => window.clearInterval(t);
  }, [reload]);
  const g = q.data;
  if (!g) return null;
  const focus = focusText(g);
  const plan = planLine(g);
  return (
    <>
      <div className="pane-guide">
        {plan ? (
          <button className="pane-guide-plan ellipsis" onClick={() => setOpen(true)} title={`${plan.label}: ${plan.text}${plan.left > 0 ? tr(`（残り ${plan.left}）`, ` (${plan.left} left)`) : ""}\n${g.plan?.file ?? ""}`}>
            <span className="dim">{plan.label}</span> {plan.text}
            {plan.left > 0 && <span className="dim">{tr(` · 残り ${plan.left}`, ` · ${plan.left} left`)}</span>}
          </button>
        ) : focus != null && (
          <span className="pane-guide-focus ellipsis" title={tr(`今やること（${g.focus?.file}）: ${focus}`, `Current focus (${g.focus?.file}): ${focus}`)}>
            <span className="dim">{tr("今やること", "Current focus")}</span> {focus}
          </span>
        )}
        <ExecutionLink runId={runId} />
        <button className="pane-guide-open" onClick={() => setOpen(true)} title={tr("このセッションが従っているものを見る", "See what this session follows")}>
          {countsLabel(g)}
        </button>
      </div>
      {/* 見出し（.pane-head）の title のツールチップを一覧に被せないよう、外に描く */}
      {open &&
        createPortal(
          <Modal title={tr(`従っているもの：${title}`, `What it follows: ${title}`)} onClose={() => setOpen(false)} wide>
            <GuidanceList g={g} focus={plan ? null : focus} />
          </Modal>,
          document.body,
        )}
    </>
  );
}

const notReported = () => <span className="dim">{tr("この CLI は知らせません", "This CLI doesn't report it")}</span>;
const none = () => <span className="dim">{tr("なし", "None")}</span>;

function GuidanceList({ g, focus }: { g: Guidance; focus: string | null }) {
  return (
    <div className="col">
      {g.plan && <PlanList plan={g.plan} />}
      <KV
        items={[
          ...(g.plan
            ? []
            : [[tr("今やること", "Current focus"), focus != null ? <span>{focus} <span className="dim mono small">{g.focus?.file}</span></span> : <span className="dim">{tr("作業フォルダで起動していません", "Not started in a working folder")}</span>] as [ReactNode, ReactNode]]),
          [tr("エージェント", "Agent"), g.agent ? `${g.agent.icon ? `${g.agent.icon} ` : ""}${g.agent.name}` : none()],
        ]}
      />
      <h4 className="ctx-h">{tr(`起動時に渡した知識（${g.knowledge.length}件）`, `Knowledge passed at start (${g.knowledge.length})`)}</h4>
      {g.knowledge.length === 0 ? (
        none()
      ) : (
        <table className="tbl ctx-tbl">
          <tbody>
            {g.knowledge.map((k) => (
              <tr key={k.id}>
                <td className="fill">{k.title ?? <span className="dim">{tr("（消えた項目）", "(deleted item)")}</span>}</td>
                <td className="nowrap small">{layerLabel(k.layer)}</td>
                <td className="nowrap small">{k.delivery === "on_demand" ? <Pill>{tr("必要なとき", "When needed")}</Pill> : tr("いつも", "Always")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <h4 className="ctx-h">{g.skills ? tr(`読み込んだスキル（${g.skills.length}件）`, `Skills loaded (${g.skills.length})`) : tr("読み込んだスキル", "Skills loaded")}</h4>
      {g.skills == null ? notReported() : g.skills.length === 0 ? none() : <div className="mono small">{g.skills.join(", ")}</div>}
      <h4 className="ctx-h">{g.instructions ? tr(`読まれた指示ファイル（${g.instructions.length}件）`, `Instruction files read (${g.instructions.length})`) : tr("読まれた指示ファイル", "Instruction files read")}</h4>
      {g.instructions == null ? (
        notReported()
      ) : g.instructions.length === 0 ? (
        <span className="dim">{tr("まだ知らされていません", "Not reported yet")}</span>
      ) : (
        <table className="tbl ctx-tbl">
          <tbody>
            {g.instructions.map((l) => (
              <tr key={l.path}>
                <td className="fill">
                  <div className="mono small ellipsis" title={l.path}>
                    {l.path}
                  </div>
                </td>
                <td className="dim small nowrap">{l.memoryType ?? "—"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

/** タスク画面の「計画」（DEC-20261212-live-work-plan）：最新のセッションの作業フォルダにある、このタスクの計画。作業フォルダでなければ出さない */
export function TaskPlan({ runId }: { runId: string }) {
  const q = useQuery(["runs"], () => call<Guidance>("run_guidance", { runId }), [runId]);
  const reload = q.reload;
  useEffect(() => {
    const t = window.setInterval(reload, REFRESH_MS);
    return () => window.clearInterval(t);
  }, [reload]);
  const plan = q.data?.plan;
  if (!plan) return null;
  return (
    <Card title={tr("計画", "Plan")} actions={<span className="dim mono small ellipsis" title={plan.file}>{plan.file}</span>}>
      <PlanList plan={plan} heading={false} />
    </Card>
  );
}

/** 作業の計画（DEC-20261212-live-work-plan）：今・残り・済み。AI と人が書くファイルの今の内容 */
function PlanList({ plan, heading = true }: { plan: NonNullable<Guidance["plan"]>; heading?: boolean }) {
  const list = (items: string[], mark: string) =>
    items.length === 0 ? (
      none()
    ) : (
      <ul className="plan-list">
        {items.map((t, i) => (
          <li key={i}>
            <span className="dim mono">{mark}</span> {t}
          </li>
        ))}
      </ul>
    );
  return (
    <>
      {heading && (
        <h4 className="ctx-h">
          {tr("計画", "Plan")} <span className="dim mono small">{plan.file}</span>
        </h4>
      )}
      {!plan.exists ? (
        <span className="dim">{tr("ファイルがありません", "No file")}</span>
      ) : (
        <KV
          items={[
            [tr("今", "Now"), plan.now.length > 0 ? plan.now.join(" / ") : <span className="dim">{tr("まだ", "Not yet")}</span>],
            [tr(`残り（${plan.next.length}）`, `Left (${plan.next.length})`), list(plan.next, "[ ]")],
            [tr(`済み（${plan.done.length}）`, `Done (${plan.done.length})`), list(plan.done, "[x]")],
          ]}
        />
      )}
    </>
  );
}
