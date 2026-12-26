// IPC読取モデルの取得フック。ドメイン変更通知（entity単位）で再取得する。スケルトンを無限表示しない。
import { useCallback, useEffect, useRef, useState } from "react";
import { IpcError, onDomainChanged } from "./ipc";

export interface QueryState<T> {
  data: T | undefined;
  error: IpcError | null;
  loading: boolean;
  reload: () => void;
}

export function useQuery<T>(entities: string[], fetcher: () => Promise<T>, deps: unknown[]): QueryState<T> {
  const [data, setData] = useState<T | undefined>(undefined);
  const [error, setError] = useState<IpcError | null>(null);
  const [loading, setLoading] = useState(true);
  const seq = useRef(0);
  const fetcherRef = useRef(fetcher);
  fetcherRef.current = fetcher;

  const reload = useCallback(() => {
    const my = ++seq.current;
    fetcherRef
      .current()
      .then((d) => {
        if (my !== seq.current) return;
        setData(d);
        setError(null);
      })
      .catch((e) => {
        if (my !== seq.current) return;
        setError(e instanceof IpcError ? e : new IpcError({ code: "INTERNAL", message: String(e), retryable: false }));
      })
      .finally(() => {
        if (my === seq.current) setLoading(false);
      });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);

  useEffect(() => {
    setLoading(true);
    reload();
  }, [reload]);

  const key = entities.join(",");
  useEffect(() => {
    if (entities.length === 0) return;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const off = onDomainChanged((entity) => {
      if (!entities.includes(entity) && !entities.includes("*")) return;
      if (timer) clearTimeout(timer);
      timer = setTimeout(reload, 200);
    });
    return () => {
      off();
      if (timer) clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, reload]);

  return { data, error, loading, reload };
}

/** 一定間隔で再取得（経過時間表示など）。 */
export function useTick(ms: number): number {
  const [n, setN] = useState(0);
  useEffect(() => {
    const t = setInterval(() => setN((x) => x + 1), ms);
    return () => clearInterval(t);
  }, [ms]);
  return n;
}
