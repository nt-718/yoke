// 一覧の「通知」（DEC-20261226-phone-alerts）：答えを待っている会話を、この端末に知らせる。20秒は app/push.rs の WAIT。
import { tr } from "../shared/i18n";
import { toastError } from "../shared/notify";
import { Button } from "../shared/ui";
import { turnOff, turnOn, type PushState } from "./push";

export const pushLabel = (s: PushState) => (s === "on" ? tr("通知 オン", "Alerts on") : tr("通知 オフ", "Alerts off"));

export function PushMenu({ state, onChange }: { state: PushState; onChange: (s: PushState) => void }) {
  const run = (act: () => Promise<PushState>) => act().then(onChange).catch(toastError);
  return (
    <div className="mb-menu">
      {state === "on" ? (
        <div className="mb-menu-act">
          <span className="grow">{tr("承認や質問に20秒答えがないと、この端末に知らせます", "This device is alerted when an approval or question goes unanswered for 20 seconds")}</span>
          <Button size="sm" onClick={() => run(turnOff)}>
            {tr("やめる", "Stop")}
          </Button>
        </div>
      ) : state === "off" ? (
        <>
          <p>{tr("承認や質問に20秒答えがないとき、この端末に知らせます。", "Get an alert on this device when an approval or question goes unanswered for 20 seconds.")}</p>
          <p className="dim small">{tr("出るのは、承認待ちなどの種類とタスク名だけです。Apple・Google などの通知のサーバーを通りますが、暗号化してあり中身は読めません。", "It shows only the kind (such as an approval) and the task name. It passes through your browser's notification server (Apple, Google and so on), encrypted so they can't read it.")}</p>
          <div className="mb-menu-act">
            <Button variant="primary" onClick={() => run(turnOn)} busyLabel={tr("確かめています…", "Checking…")}>
              {tr("通知を受け取る", "Get alerts")}
            </Button>
          </div>
        </>
      ) : state === "needsHome" ? (
        <p>{tr("iPhone・iPad では、ホーム画面から開いたときだけ受け取れます。共有 →「ホーム画面に追加」をして、ホーム画面の yoke を開き、Mac の「スマホを登録」で出した合言葉でもう一度登録してください。", "On iPhone and iPad, alerts only work when yoke is opened from the Home Screen. Tap Share → Add to Home Screen, open yoke from there, and register again with the code from “Register a phone” on your Mac.")}</p>
      ) : state === "denied" ? (
        <p>{tr("この端末の設定で、yoke の通知が止められています。スマホの設定かブラウザの設定で、通知を許してください。", "Notifications from yoke are blocked on this device. Allow them in your phone's or browser's settings.")}</p>
      ) : (
        <p>{tr("このブラウザでは通知を受け取れません。", "This browser can't receive notifications.")}</p>
      )}
    </div>
  );
}
