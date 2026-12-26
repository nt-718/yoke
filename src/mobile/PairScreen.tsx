// 端末の登録（DEC-20261224-phone-remote）：Mac の設定に出た合言葉を入れ、Mac の画面で許可されるのを待つ。
import { useEffect, useRef, useState } from "react";
import { tr } from "../shared/i18n";
import { errorMessage } from "../shared/api/ipc";
import { Button, Field, Spinner } from "../shared/ui";
import { keepPageKey, post } from "./http";
import { supportHere } from "./push";
import { codeReady, deviceNameGuess, formatCode, pairCode } from "./model";

const POLL_MS = 1500;

export function PairScreen({ onDone }: { onDone: () => void }) {
  // QR で開いたら、合言葉は入っている
  const [scanned, setScanned] = useState(() => pairCode(location.hash));
  const [code, setCode] = useState(scanned);
  const [name, setName] = useState(() => deviceNameGuess(navigator.userAgent, navigator.maxTouchPoints));
  const [err, setErr] = useState<string | null>(null);
  const [wait, setWait] = useState<{ claim: string; check: string } | null>(null);
  const done = useRef(onDone);
  done.current = onDone;

  useEffect(() => {
    const read = () => {
      const c = pairCode(location.hash);
      if (!c) return;
      setScanned(c);
      setCode(c);
      // 使い終わる合言葉を、場所の欄に残さない
      history.replaceState(null, "", "#/");
    };
    read();
    window.addEventListener("hashchange", read);
    return () => window.removeEventListener("hashchange", read);
  }, []);

  const submit = async () => {
    setErr(null);
    try {
      const r = await post<{ claim: string; check: string }>("/api/pair", { code, name: name.trim() });
      if (r.ok) setWait(r.data);
      else setErr(errorMessage(r.error));
    } catch {
      setErr(tr("Mac の yoke につながりません", "Can't reach yoke on your Mac"));
    }
  };

  useEffect(() => {
    if (!wait) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = async () => {
      try {
        const r = await post<{ registered: boolean; key?: string }>("/api/pair/claim", { claim: wait.claim });
        if (stopped) return;
        if (!r.ok) {
          setErr(errorMessage(r.error));
          setCode("");
          setWait(null);
          return;
        }
        if (r.data.registered) {
          if (r.data.key) keepPageKey(r.data.key);
          done.current();
          return;
        }
      } catch {
        // つながらない間は、次の確認で試す
      }
      if (!stopped) timer = setTimeout(tick, POLL_MS);
    };
    void tick();
    return () => {
      stopped = true;
      if (timer) clearTimeout(timer);
    };
  }, [wait]);

  return (
    <main className="mb-pair">
      <h1>{tr("yoke にこの端末を登録", "Register this device with yoke")}</h1>
      {wait ? (
        <>
          <p>{tr("Mac の画面に同じ番号が出ていれば、「登録する」を押してください。", "If your Mac shows the same number, press “Register” there.")}</p>
          <div className="mb-check" aria-label={tr(`番号 ${wait.check}`, `Number ${wait.check}`)}>
            {wait.check}
          </div>
          <p className="dim">
            <Spinner /> {tr("Mac での操作を待っています", "Waiting for your Mac")}
          </p>
          <Button variant="ghost" onClick={() => setWait(null)}>
            {tr("やめる", "Cancel")}
          </Button>
        </>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (codeReady(code)) void submit();
          }}
        >
          <p>{scanned && scanned === code ? tr("合言葉は入っています。「登録を頼む」を押してください。", "The code is filled in. Press “Ask to register”.") : tr("Mac の yoke で「設定 → スマホ → スマホを登録」を押し、出てきた合言葉を入れてください。", "On your Mac, open yoke's Settings → Phone → Register a phone, then type the code shown.")}</p>
          {supportHere() === "needsHome" && <p className="dim small">{tr("通知も受け取るなら、先に 共有 →「ホーム画面に追加」をして、ホーム画面の yoke から登録してください。合言葉は Mac の画面に出ています。", "To get alerts too, first tap Share → Add to Home Screen, then register from yoke on your Home Screen. The code is on your Mac.")}</p>}
          <Field label={tr("合言葉", "Code")}>
            <input className="mono mb-code" value={code} onChange={(e) => setCode(formatCode(e.target.value))} placeholder="ABCD-2345" autoComplete="off" autoCapitalize="characters" autoCorrect="off" spellCheck={false} />
          </Field>
          <Field label={tr("この端末の名前", "Name of this device")}>
            <input value={name} onChange={(e) => setName(e.target.value)} maxLength={40} placeholder={tr("例：iPhone", "e.g. iPhone")} autoComplete="off" />
          </Field>
          {err && (
            <p className="mb-err" role="alert">
              {err}
            </p>
          )}
          <Button type="submit" variant="primary" disabled={!codeReady(code)}>
            {tr("登録を頼む", "Ask to register")}
          </Button>
        </form>
      )}
    </main>
  );
}
