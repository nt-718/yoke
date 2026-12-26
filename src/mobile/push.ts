// スマホへの通知（DEC-20261226-phone-alerts）：この端末で受け取る・やめる。受ける部品は public/phone-sw.js。
import { useEffect, useState } from "react";
import { call } from "../shared/api/ipc";

/** needsHome：iPhone は、ホーム画面に追加した画面でしか受け取れない */
export type PushSupport = "ok" | "needsHome" | "unsupported";
export type PushState = "on" | "off" | "denied" | Exclude<PushSupport, "ok">;

export const isIos = (ua: string, touchPoints: number) => /iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && touchPoints > 1);

export function pushSupport(env: { api: boolean; ios: boolean; home: boolean }): PushSupport {
  if (env.api) return "ok";
  return env.ios && !env.home ? "needsHome" : "unsupported";
}

export const supportHere = (): PushSupport =>
  pushSupport({
    api: "serviceWorker" in navigator && "PushManager" in window && "Notification" in window,
    ios: isIos(navigator.userAgent, navigator.maxTouchPoints),
    home: window.matchMedia("(display-mode: standalone)").matches,
  });

/** 本体の鍵の文字列を、ブラウザに渡す形にする */
export function keyBytes(key: string): Uint8Array<ArrayBuffer> {
  const raw = atob(key.replace(/-/g, "+").replace(/_/g, "/"));
  return Uint8Array.from(raw, (c) => c.charCodeAt(0));
}

const registration = () => navigator.serviceWorker.getRegistration("/");
const subscription = async () => (await (await registration())?.pushManager.getSubscription()) ?? null;

interface Remote {
  publicKey: string;
  endpoint: string | null;
}

async function subscribe(key: string) {
  await navigator.serviceWorker.register("/phone-sw.js");
  const reg = await navigator.serviceWorker.ready;
  // 登録し直すと鍵が変わる。前の鍵のままでは届かない
  await (await reg.pushManager.getSubscription())?.unsubscribe();
  const s = await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: keyBytes(key) });
  const keys = s.toJSON().keys;
  await call("push_on", { endpoint: s.endpoint, p256dh: keys?.p256dh, auth: keys?.auth });
}

async function readState(): Promise<PushState> {
  const support = supportHere();
  if (support !== "ok") return support;
  if (Notification.permission === "denied") return "denied";
  const remote = await call<Remote>("push_state");
  if (!remote.endpoint || Notification.permission !== "granted") return "off";
  // 送り先はブラウザが変えることがある。オンのままなら、新しい送り先を伝え直す
  if ((await subscription())?.endpoint !== remote.endpoint) await subscribe(remote.publicKey);
  return "on";
}

export async function turnOn(): Promise<PushState> {
  // 許可の確認は、押した操作のすぐ後でないと出ない。先に聞く
  const permission = await Notification.requestPermission();
  if (permission !== "granted") return permission === "denied" ? "denied" : "off";
  await subscribe((await call<Remote>("push_state")).publicKey);
  return "on";
}

export async function turnOff(): Promise<PushState> {
  await call("push_off");
  await (await subscription())?.unsubscribe();
  return "off";
}

/** この端末の状態。確かめている間・つながらないときは null */
export function usePush() {
  const [state, setState] = useState<PushState | null>(null);
  useEffect(() => {
    let stopped = false;
    readState()
      .then((s) => !stopped && setState(s))
      // 利用者の操作ではない。分からないままにし、オンとは出さない
      .catch(() => !stopped && setState((s) => s ?? null));
    return () => {
      stopped = true;
    };
  }, []);
  return [state, setState] as const;
}

/** 通知から開く。画面を見ている間は、残っている通知を消す */
export function watchNotifications(open: (runId: string) => void): () => void {
  const sw = navigator.serviceWorker;
  if (!sw) return () => {};
  const onMessage = (e: MessageEvent) => {
    if (typeof e.data?.openRun === "string") open(e.data.openRun);
  };
  const clear = async () => {
    if (document.hidden) return;
    try {
      for (const n of (await (await registration())?.getNotifications()) ?? []) n.close();
    } catch {
      // 消せないブラウザでは、残ったままにする
    }
  };
  void clear();
  sw.addEventListener("message", onMessage);
  sw.startMessages();
  document.addEventListener("visibilitychange", clear);
  return () => {
    sw.removeEventListener("message", onMessage);
    document.removeEventListener("visibilitychange", clear);
  };
}
