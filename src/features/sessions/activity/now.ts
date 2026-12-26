// いまの動き（DEC-20261202-live-activity-in-overview）：稼働中のセッションが今していること（実行中のツール・考え中）。
// Rust の session_now が会話ログの末尾と活動状態から作る。1つの読み取りを、ダッシュボード・サイドメニュー・チャットで共有する。
// 版（rev）は会話ログの追記を表し、チャットはこれが変わったらすぐ読み直す（端末と同じ時点で表示する）。
import { useEffect } from "react";
import { create } from "zustand";
import { call } from "../../../shared/api/ipc";
import { tr } from "../../../shared/i18n";
import type { AgentRow, BgRow } from "./agentsView";

export type NowStep =
  | { kind: "tool"; name: string; title: string; since: string | null; others: number }
  | { kind: "thinking"; since: string | null };

export interface NowEntry {
  rev: number | null;
  step: NowStep | null;
  /** 動いているサブエージェント（DEC-20261210-show-subagents-and-background。応答が終わっても裏で動き続けるものを含む） */
  agents?: AgentRow[];
  /** 裏で動いている、サブエージェント以外の作業 */
  background?: BgRow[];
}

/** 動いているものがあるときの間隔。会話ログは1ブロック書き終えるたびに追記される */
const FAST_MS = 500;
/** 動いているものがないときの間隔（新しいセッションに気付くため） */
const SLOW_MS = 1500;

const useNowStore = create<{ byRun: Record<string, NowEntry> }>(() => ({ byRun: {} }));

let users = 0;
let looping = false;
let lastJson = "";

async function loop() {
  while (users > 0) {
    let wait = SLOW_MS;
    if (!document.hidden) {
      try {
        const v = await call<Record<string, NowEntry>>("session_now");
        const j = JSON.stringify(v);
        if (j !== lastJson) {
          lastJson = j;
          useNowStore.setState({ byRun: v });
        }
        if (Object.values(v).some((e) => e.step)) wait = FAST_MS;
      } catch {
        // 読めないときは次の回に任せる（表示は前の値のまま）
      }
    }
    await new Promise((r) => setTimeout(r, wait));
  }
  looping = false;
}

function subscribe() {
  users++;
  if (!looping) {
    looping = true;
    void loop();
  }
  return () => {
    users--;
  };
}

/** 稼働中のすべてのセッションのいまの動き（runId → 値） */
export function useNowAll(): Record<string, NowEntry> {
  useEffect(subscribe, []);
  return useNowStore((s) => s.byRun);
}

/** 1つのセッションのいまの動き。稼働していない・会話ログに対応しないCLIは null */
export function useNow(runId: string | null | undefined): NowEntry | null {
  useEffect(subscribe, []);
  return useNowStore((s) => (runId ? (s.byRun[runId] ?? null) : null));
}

const FILE_TOOLS = new Set(["Read", "Write", "Edit", "MultiEdit", "NotebookEdit", "NotebookRead"]);

/** 表示する文：見出し（ツール名・考え中）、短い内容、全文（ツールチップ用） */
export function stepText(s: NowStep): { head: string; detail: string; full: string } {
  if (s.kind === "thinking") {
    const head = tr("考え中", "Thinking");
    return { head, detail: "", full: head };
  }
  // ファイルの操作は、長いパスではなくファイル名を出す（全文はツールチップ）
  const short = FILE_TOOLS.has(s.name) && s.title.includes("/") ? s.title.slice(s.title.lastIndexOf("/") + 1) : s.title;
  const more = s.others > 0 ? tr(` ほか${s.others}件`, ` +${s.others} more`) : "";
  return { head: s.name, detail: `${short}${more}`, full: `${s.name} ${s.title}${more}`.trim() };
}

/** 動きが変わったか（表示のアニメーションをやり直すかどうか）を見分けるキー */
export function stepKey(s: NowStep): string {
  return s.kind === "tool" ? `tool:${s.name}:${s.title}:${s.since ?? ""}` : `thinking:${s.since ?? ""}`;
}

/** 始まってからの秒数。時刻が分からないときは null */
export function elapsedSec(since: string | null, nowMs: number): number | null {
  if (!since) return null;
  const t = Date.parse(since);
  if (Number.isNaN(t)) return null;
  return Math.max(0, Math.floor((nowMs - t) / 1000));
}
