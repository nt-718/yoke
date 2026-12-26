// スマホの画面の行き来（DEC-20261226-phone-fewer-taps）。画面は URL の # で持ち、「←」と端末の「戻る」が同じ所へ行くようにする。
// 一覧から開いたものにはブラウザの履歴の1件ごとに印を付け、「←」では履歴を1つ戻す（一覧を履歴に積み増さない）。
import { parseRoute, routeHash, type PhoneRoute } from "./model";

const FROM_LIST = { yokeFromList: true };

/** 一覧から開いたものか（読み直しても、次の対応待ちへ進んでも残る） */
export const isFromList = (state: unknown): boolean => typeof state === "object" && state !== null && (state as Partial<typeof FROM_LIST>).yokeFromList === true;

/** 一覧から先へ進んだばかりか。端末の「戻る」「進む」で来たものには、もう印がある */
export const openedFromList = (prev: PhoneRoute, next: PhoneRoute, state: unknown): boolean => prev.screen === "list" && next.screen !== "list" && state === null;

export function watchRoute(on: (r: PhoneRoute) => void): () => void {
  let prev = parseRoute(location.hash);
  const read = () => {
    const next = parseRoute(location.hash);
    if (openedFromList(prev, next, history.state)) history.replaceState(FROM_LIST, "");
    prev = next;
    on(next);
  };
  window.addEventListener("hashchange", read);
  return () => window.removeEventListener("hashchange", read);
}

/** 今の画面を置き換える（履歴に積まない）。次の対応待ちへ進む・始めた作業を開くときに使う */
export function replaceRoute(r: PhoneRoute) {
  history.replaceState(history.state, "", routeHash(r));
  // replaceState は hashchange を出さない
  window.dispatchEvent(new HashChangeEvent("hashchange"));
}

/** 通知から会話を開く（DEC-20261226-phone-alerts）。一覧からなら先へ進み、ほかの画面からなら置き換える。どちらも「←」で一覧に戻る */
export function openRun(runId: string) {
  const next: PhoneRoute = { screen: "run", runId };
  if (parseRoute(location.hash).screen === "list") location.hash = routeHash(next);
  else replaceRoute(next);
}

/** 「←」。一覧から来ていれば履歴を1つ戻し、直接開いた画面なら一覧に置き換える */
export function goBack() {
  if (isFromList(history.state)) history.back();
  else replaceRoute({ screen: "list" });
}
