// 操作の失敗をトーストで知らせる共通の書き方（DEC-20261212-toast-failed-actions）。
// 利用者が押した操作の IPC は、失敗を捨てず（`.catch(() => {})`・catch なし）、これを通して知らせる。
import { errorMessage } from "./api/ipc";
import { useNotifications } from "./notifications/store";

/** 失敗をエラーのトーストで出す。`.catch(toastError)` や `catch (e) { toastError(e); }` で使う */
export function toastError(e: unknown): void {
  useNotifications.getState().toast("error", errorMessage(e));
}

/** 操作を待ち、失敗したらトーストで出す。成功なら値、失敗なら undefined（例外は投げない）。押したときの処理にそのまま渡せる */
export function notifyOnFail<T>(p: Promise<T>): Promise<T | undefined> {
  return p.catch((e) => {
    toastError(e);
    return undefined;
  });
}
