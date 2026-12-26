// スマホの画面（DEC-20261224-phone-remote）の全体：登録の確認 → 一覧・会話の行き来。
import { useEffect, useState } from "react";
import { setLang, tr } from "../shared/i18n";
import { call, IpcError, onDomainChanged } from "../shared/api/ipc";
import { useNotifications } from "../shared/notifications/store";
import { Button, Spinner } from "../shared/ui";
import { useLink } from "./http";
import { parseRoute, type PhoneRoute } from "./model";
import { openRun, watchRoute } from "./nav";
import { watchNotifications } from "./push";
import { NewWorkScreen } from "./NewWorkScreen";
import { PairScreen } from "./PairScreen";
import { RunList } from "./RunList";
import { RunScreen } from "./RunScreen";

function useRoute(): PhoneRoute {
  const [route, setRoute] = useState(() => parseRoute(location.hash));
  useEffect(() => watchRoute(setRoute), []);
  return route;
}

export function MobileApp() {
  const link = useLink((s) => s.state);
  const route = useRoute();

  // 登録済みかを確かめる。言葉は Mac の yoke に合わせる（本体が返す文と揃える）
  const check = () =>
    call<{ lang: string }>("app_info")
      .then((i) => {
        useLink.setState({ state: "ok" });
        setLang(i.lang === "en" ? "en" : "ja");
      })
      .catch((e) => {
        if (!(e instanceof IpcError && e.code === "AUTH_REQUIRED")) useLink.setState({ state: "offline" });
      });
  useEffect(() => {
    if (useLink.getState().state === "checking") void check();
  }, []);
  // 変更の知らせを受け始める（つながり直しの確認も兼ねる）
  useEffect(() => (link === "ok" ? onDomainChanged(() => undefined) : undefined), [link]);

  useEffect(() => watchNotifications(openRun), []);

  if (link === "checking") {
    return (
      <div className="mb-center">
        <Spinner /> {tr("つないでいます", "Connecting")}
      </div>
    );
  }
  if (link === "signedOut") return <PairScreen onDone={() => void check()} />;
  return (
    <div className="mb-app">
      {link === "offline" && (
        <div className="mb-offline" role="status">
          <span className="grow">{tr("Mac の yoke につながりません。Mac がスリープしているか、yoke が動いていません", "Can't reach yoke on your Mac. The Mac may be asleep, or yoke isn't running")}</span>
          <Button size="sm" onClick={check} busyLabel="…">
            {tr("つなぎ直す", "Retry")}
          </Button>
        </div>
      )}
      {route.screen === "run" ? <RunScreen key={route.runId} runId={route.runId} /> : route.screen === "new" ? <NewWorkScreen /> : <RunList />}
      <Toasts />
    </div>
  );
}

function Toasts() {
  const { toasts, dismissToast } = useNotifications();
  return (
    <div className="toasts mb-toasts" aria-live="polite">
      {toasts.map((t) => (
        <button key={t.id} className={`toast toast-${t.kind}`} onClick={() => dismissToast(t.id)}>
          {t.text}
        </button>
      ))}
    </div>
  );
}
