// スマホの画面と Mac の yoke の通信（DEC-20261224-phone-remote）。操作は POST /api/call、変更の知らせは /api/changes を待つ。
// 端末の鍵は2つ1組：HttpOnly の Cookie（画面のコードからは読めない）と、ここで持つ片方（別のポートのサーバーには届かない）。
import { create } from "zustand";
import { tr } from "../shared/i18n";
import { IpcError, type CommandResult, type Transport } from "../shared/api/ipc";

/** checking：確かめている、ok：使える、offline：つながらない、signedOut：登録されていない */
export type LinkState = "checking" | "ok" | "offline" | "signedOut";
export const useLink = create<{ state: LinkState }>(() => ({ state: "checking" }));
const setLink = (state: LinkState) => {
  if (useLink.getState().state !== state) useLink.setState({ state });
};

const CALL_TIMEOUT = 40_000;
/** 本体は最長25秒で返す */
const CHANGES_TIMEOUT = 35_000;
/** 番号がつながらないとき（yoke の再起動・長い中断）に取り直すもの */
export const ENTITIES = ["runs", "attention", "sessions", "tasks", "projects", "profiles", "units"];
/** 動かす操作。返事がなくても届いていることがある */
const ACTS = new Set(["session_send_prompt", "session_stop", "approval_answer", "work_start", "push_on", "push_off"]);

const KEY = "yoke.deviceKey";
/** 保存できないブラウザの設定でも、開いている間は使えるように控えておく */
let held = "";
const pageKey = () => {
  try {
    return localStorage.getItem(KEY) || held || "1";
  } catch {
    return held || "1";
  }
};
/** 登録で受け取った、画面の側の鍵を持つ */
export function keepPageKey(key: string) {
  held = key;
  try {
    localStorage.setItem(KEY, key);
  } catch {
    // 閉じるまでは使える
  }
}

export async function post<T = any>(path: string, body: unknown, timeout = CALL_TIMEOUT, signal?: AbortSignal): Promise<CommandResult<T>> {
  const limit = AbortSignal.timeout(timeout);
  const res = await fetch(path, {
    method: "POST",
    headers: { "content-type": "application/json", "x-yoke-remote": pageKey() },
    credentials: "same-origin",
    cache: "no-store",
    body: JSON.stringify(body),
    signal: signal ? AbortSignal.any([limit, signal]) : limit,
  });
  const r = (await res.json()) as CommandResult<T>;
  if (res.status === 401) setLink("signedOut");
  return r;
}

export const httpTransport: Transport = {
  invoke: async (cmd, args) => {
    // 会話の中のリンクは、スマホのブラウザで開く
    if (cmd === "open_external") {
      window.open(String(args?.url), "_blank", "noopener,noreferrer");
      return { ok: true, data: null };
    }
    try {
      return await post("/api/call", { method: cmd, params: args ?? {} });
    } catch {
      if (!ACTS.has(cmd)) setLink("offline");
      throw new IpcError({
        code: "IO",
        message: ACTS.has(cmd) ? tr("Mac から返事がありません。届いていることもあるので、もう一度押す前に画面で確かめてください", "No reply from your Mac. It may have gone through, so check the screen before trying again") : tr("Mac の yoke につながりません", "Can't reach yoke on your Mac"),
        retryable: true,
      });
    }
  },
  listen: (on) => void changesLoop(on),
};

interface ChangesReply {
  epoch: string;
  cursor: number;
  reset: boolean;
  changes: { entity: string; id: string | null }[];
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const untilVisible = () =>
  new Promise<void>((done) => {
    if (!document.hidden) return done();
    const on = () => {
      if (document.hidden) return;
      document.removeEventListener("visibilitychange", on);
      done();
    };
    document.addEventListener("visibilitychange", on);
  });

/** 次に試すまでの間：1秒から倍に、最長15秒 */
export const backoff = (failures: number) => Math.min(15_000, 1000 * 2 ** Math.min(failures - 1, 4));

async function changesLoop(on: (entity: string, id: string | null) => void) {
  let at = { epoch: "", cursor: 0 };
  let failures = 0;
  for (;;) {
    // 画面を閉じている間は待たない（電池・通信）。戻ったら、止まっているかもしれない要求を捨ててすぐ問い合わせる
    await untilVisible();
    if (useLink.getState().state === "signedOut") {
      await sleep(1000);
      continue;
    }
    const abort = new AbortController();
    const wake = () => abort.abort();
    document.addEventListener("visibilitychange", wake);
    try {
      const r = await post<ChangesReply>("/api/changes", { epoch: at.epoch, since: at.cursor }, CHANGES_TIMEOUT, abort.signal);
      if (r.ok) {
        failures = 0;
        at = { epoch: r.data.epoch, cursor: r.data.cursor };
        setLink("ok");
        if (r.data.reset) for (const e of ENTITIES) on(e, null);
        else for (const c of r.data.changes) on(c.entity, c.id);
      } else {
        await sleep(backoff(++failures));
      }
    } catch {
      if (!abort.signal.aborted) {
        setLink("offline");
        await sleep(backoff(++failures));
      }
    } finally {
      document.removeEventListener("visibilitychange", wake);
    }
  }
}
