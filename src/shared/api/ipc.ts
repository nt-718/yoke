// Tauri IPCクライアント。すべてのコマンドは CommandResult<T> を返す（docs/14-ipc-contract.md）。
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { tr } from "../i18n";

export type ErrorCode = "VALIDATION" | "NOT_FOUND" | "CONFLICT" | "UNSUPPORTED" | "AUTH_REQUIRED" | "PROCESS_FAILED" | "IO" | "INTERNAL" | "DENIED";
export interface AppError {
  code: ErrorCode;
  message: string;
  retryable: boolean;
  detailId?: string;
}
export type CommandResult<T> = { ok: true; data: T } | { ok: false; error: AppError };

export class IpcError extends Error {
  constructor(public readonly error: AppError) {
    super(error.message);
  }
  get code() {
    return this.error.code;
  }
}

type Handler = (entity: string, id: string | null) => void;

/** 本体との通信。既定は Tauri。スマホの画面（src/mobile）は、最初に HTTP へ差し替える（DEC-20261224-phone-remote） */
export interface Transport {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<CommandResult<any>>;
  /** ドメインの変更通知を受け始める（最初の購読で1回だけ呼ぶ） */
  listen: (on: Handler) => void;
}

let transport: Transport = {
  invoke: (cmd, args) => invoke<CommandResult<any>>(cmd, args),
  listen: (on) => void listen<{ cursor: number; entity: string; id: string | null }>("domain:changed", (ev) => on(ev.payload.entity, ev.payload.id)),
};

export function setTransport(t: Transport) {
  transport = t;
}

export async function call<T = any>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  let r: CommandResult<T>;
  try {
    r = await transport.invoke(cmd, args);
  } catch (e) {
    if (e instanceof IpcError) throw e;
    throw new IpcError({ code: "INTERNAL", message: tr(`アプリ内部の呼び出しに失敗しました（${String(e).slice(0, 200)}）`, `An internal call failed (${String(e).slice(0, 200)})`), retryable: false });
  }
  if (r && (r as any).ok === true) return (r as any).data as T;
  if (r && (r as any).ok === false) throw new IpcError((r as any).error);
  throw new IpcError({ code: "INTERNAL", message: tr("応答の形式が不正です", "Invalid response format"), retryable: false });
}

/** 失敗をトーストなどに出す文。message がない・空のときも「undefined」や空にしない（DEC-20261212-toast-failed-actions） */
export function errorMessage(e: unknown): string {
  const msg = e instanceof Error ? e.message : typeof e === "object" && e !== null && typeof (e as any).message === "string" ? (e as any).message : typeof e === "string" ? e : "";
  return msg.trim() || tr("不明なエラーが起きました", "An unknown error occurred");
}

// ---- ドメイン変更通知。購読者はentity単位でsnapshotを再取得する ----
const handlers = new Set<Handler>();
let listening = false;

function ensureListening() {
  if (listening) return;
  listening = true;
  transport.listen((entity, id) => {
    for (const h of handlers) h(entity, id);
  });
}

export function onDomainChanged(h: Handler): () => void {
  ensureListening();
  handlers.add(h);
  return () => handlers.delete(h);
}

export function newRequestId(): string {
  return `req_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}
