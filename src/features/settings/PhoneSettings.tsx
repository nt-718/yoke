// 設定の「スマホ」（DEC-20261224-phone-remote）：スマホの画面のオンオフ、スマホから開けるようにする手順（DEC-20261224-phone-over-tailscale）、端末の登録・解除。
// 通知を受け取るかは、スマホの画面で決める（DEC-20261226-phone-alerts）。登録の許可・解除は、この画面の操作だけ（スマホ・yoke-cli からはできない）。
import { useEffect } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { askConfirm } from "../../shared/confirm";
import { fmtRelative } from "../../shared/format";
import { tr } from "../../shared/i18n";
import { useUi } from "../../app/navigation/store";
import { notifyOnFail } from "../../shared/notify";
import { Button, Card, CopyButton, ErrorBox, Hint, Toggle } from "../../shared/ui";
import { useQuery } from "../../shared/api/useQuery";
import { TextSetting } from "./TextSetting";

interface RemoteStatus {
  enabled: boolean;
  running: boolean;
  error: string | null;
  localUrl: string | null;
  publicUrl: string | null;
  offer: { code: string; expiresInSec: number; qr: { size: number; path: string } | null } | null;
  request: { id: string; name: string; check: string } | null;
  devices: { id: string; name: string; createdAt: string; lastUsedAt: string | null; push: 0 | 1 }[];
}

/** この Mac の Tailscale の状態（読むだけ） */
interface TailscaleLink {
  state: "missing" | "stopped" | "unset" | "taken" | "ready" | "public" | "unknown";
  host: string | null;
  error: string | null;
  command: string;
}

export function PhoneSettings({ enabled, publicHost, save }: { enabled: boolean; publicHost: string; save: (patch: any) => Promise<boolean> }) {
  const toast = useUi((s) => s.toast);
  const q = useQuery(["remote", "settings"], () => call<RemoteStatus>("remote_status"), []);
  const s = q.data;
  const run = (cmd: string, args?: Record<string, unknown>) =>
    call(cmd, args)
      .then(q.reload)
      .catch((e) => {
        toast("error", errorMessage(e));
        q.reload();
      });
  // 合言葉・確認の期限が切れたら表示を消す
  const pending = !!s?.offer || !!s?.request;
  useEffect(() => {
    if (!pending) return;
    const t = setInterval(q.reload, 5000);
    return () => clearInterval(t);
  }, [pending, q.reload]);
  const revoke = async (d: RemoteStatus["devices"][number]) => {
    const ok = await askConfirm({ title: tr("端末の解除", "Remove device"), message: tr(`「${d.name}」から yoke を使えなくします。また使うには、登録し直します`, `“${d.name}” will no longer be able to use yoke. Register it again to use it`), label: tr("解除", "Remove") });
    if (ok) await run("remote_device_revoke", { id: d.id });
  };
  return (
    <Card
      title={<Hint text={tr("スマホのブラウザから、セッションを見る・指示を送る・止める・承認に答えることができます。Mac がスリープ中・yoke の終了中は使えません", "From your phone's browser: view sessions, send instructions, stop them, and answer approvals. Not available while the Mac sleeps or yoke is closed")}>{tr("スマホ", "Phone")}</Hint>}
      actions={
        s?.running &&
        !pending && (
          <Button size="sm" onClick={() => run("remote_pair_begin")}>
            {tr("スマホを登録", "Register a phone")}
          </Button>
        )
      }
    >
      <Toggle checked={enabled} onChange={(v) => void save({ remoteEnabled: v }).then(q.reload)} label={tr("スマホから使う", "Use from your phone")} hint={tr("登録した端末は、承認に答えられます（＝この Mac でコマンドを実行できます）。自分の端末だけを登録してください", "Registered devices can answer approvals, which means they can run commands on this Mac. Register only your own devices")} />
      <ErrorBox error={q.error} onRetry={q.reload} />
      {s?.error && (
        <div className="small amber" role="alert">
          {s.error}
        </div>
      )}
      {s?.running && !s.publicUrl && (
        <div className="dim small">
          {tr("いまはこの Mac の中からだけ開けます", "Only this Mac can open it for now")} <span className="mono">{s.localUrl}</span>
        </div>
      )}
      {s?.running && <PhoneLink url={s.publicUrl} publicHost={publicHost} save={(v) => save({ remotePublicHost: v }).then((ok) => (q.reload(), ok))} />}
      {s?.request ? (
        <div className="notice notice-amber" role="alert">
          <div>{tr(<>「{s.request.name}」を登録しますか？ スマホに出ている番号が <b className="mono">{s.request.check}</b> なら、あなたの端末です</>, <>Register “{s.request.name}”? It's your device if the phone shows <b className="mono">{s.request.check}</b></>)}</div>
          <div className="row" style={{ marginTop: 8 }}>
            <Button size="sm" variant="primary" onClick={() => run("remote_pair_answer", { id: s.request!.id, allow: true })}>
              {tr("登録する", "Register")}
            </Button>
            <Button size="sm" onClick={() => run("remote_pair_answer", { id: s.request!.id, allow: false })}>
              {tr("断る", "Refuse")}
            </Button>
          </div>
        </div>
      ) : s?.offer ? (
        <div className="notice">
          <div className="small">
            {s.offer.qr
              ? tr("スマホのカメラで読み取り、「登録を頼む」を押してください（5分以内・1回だけ）。読み取れなければ、上の場所を開いてこの合言葉を入れます", "Scan this with your phone's camera, then press “Ask to register” (within 5 minutes, one use). If you can't scan it, open the address above and type this code")
              : tr("スマホで yoke を開き、この合言葉を入れてください（5分以内・1回だけ）", "Open yoke on your phone and type this code (within 5 minutes, one use)")}
          </div>
          <div className="row" style={{ marginTop: 8 }}>
            {s.offer.qr && <Qr {...s.offer.qr} />}
            <b className="mono grow" style={{ fontSize: 20 }}>
              {s.offer.code}
            </b>
            <Button size="sm" variant="ghost" onClick={() => run("remote_pair_cancel")}>
              {tr("やめる", "Cancel")}
            </Button>
          </div>
        </div>
      ) : null}
      {(s?.devices ?? []).map((d) => (
        <div key={d.id} className="row small" style={{ padding: "4px 0", borderBottom: "1px solid var(--border-soft)" }}>
          <span className="grow">
            {d.name} <span className="dim">{d.lastUsedAt ? tr(`最後に使用 ${fmtRelative(d.lastUsedAt)}`, `Last used ${fmtRelative(d.lastUsedAt)}`) : tr("未使用", "Not used yet")}</span>
            {d.push === 1 && <span className="dim"> · {tr("通知オン", "Alerts on")}</span>}
          </span>
          <Button size="sm" onClick={() => revoke(d)}>
            {tr("解除", "Remove")}
          </Button>
        </div>
      ))}
    </Card>
  );
}

/** スマホから開けるようにする手順（DEC-20261224-phone-over-tailscale）。yoke は Tailscale の状態を読むだけで、開くコマンドは人が実行する */
function PhoneLink({ url, publicHost, save }: { url: string | null; publicHost: string; save: (host: string) => Promise<boolean> }) {
  const q = useQuery([], () => call<TailscaleLink>("remote_tailscale"), []);
  // ターミナルやアプリで操作して戻ってきたら、確かめ直す
  useEffect(() => {
    window.addEventListener("focus", q.reload);
    return () => window.removeEventListener("focus", q.reload);
  }, [q.reload]);
  const t = q.data;
  const place = url && (
    <div className="row small phone-copy">
      <span className="mono grow ellipsis">{url}</span>
      <CopyButton action text={() => url} label={tr("開く場所をコピー", "Copy the address")} />
    </div>
  );
  if (!t) return <>{place || <ErrorBox error={q.error} onRetry={q.reload} />}</>;
  const named = !!t.host && url === `https://${t.host}/`;
  if (t.state === "ready" && named) return <>{place}</>;
  const joined = !["missing", "stopped", "unknown"].includes(t.state);
  const step = (done: boolean) => ({ className: done ? "done" : undefined, "aria-label": done ? tr("済み", "Done") : undefined });
  return (
    <>
      {place}
      {t.state === "public" && (
        <div className="notice notice-red" role="alert">
          {tr("Tailscale の Funnel で、インターネットに公開されています。この状態ではスマホの画面を使えません。2 のコマンドを実行し直すと、自分の端末だけに戻ります", "Tailscale Funnel is exposing this to the internet, so the phone screen won't work. Run the command in step 2 again to limit it to your own devices")}
        </div>
      )}
      {t.state === "unknown" && (
        <div className="small amber" role="alert">
          {tr("Tailscale の状態を確かめられませんでした", "Couldn't check Tailscale")} {t.error && <span className="mono">{t.error}</span>}
        </div>
      )}
      <div className="small">{tr("外出先のスマホからも開けるようにする", "Open it from your phone, even away from home")}</div>
      <ol className="phone-steps small">
        <li {...step(joined)}>
          {tr("Mac とスマホに Tailscale を入れ、同じアカウントでログインします", "Install Tailscale on your Mac and phone, and log in with the same account")}{" "}
          <a
            href="#"
            style={{ whiteSpace: "nowrap" }}
            onClick={(e) => {
              e.preventDefault();
              void notifyOnFail(call("open_external", { url: "https://tailscale.com/download" }));
            }}
          >
            {tr("入手する ↗", "Get it ↗")}
          </a>
          {t.state === "missing" && <div className="dim">{tr("この Mac には、まだ入っていません", "Not installed on this Mac yet")}</div>}
          {t.state === "stopped" && <div className="amber">{tr("この Mac の Tailscale がつながっていません。Tailscale のアプリでつないでください", "Tailscale isn't connected on this Mac. Connect it in the Tailscale app")}</div>}
        </li>
        <li {...step(t.state === "ready")}>
          <Hint text={tr("自分の Tailscale の端末だけに、https で開く設定です。最初は Tailscale のページが出るので、HTTPS を許可します", "Makes it available over https, only to devices on your own Tailscale network. The first time, Tailscale shows a page to allow HTTPS")}>{tr("Mac のターミナルで、これを実行します", "Run this in a terminal on your Mac")}</Hint>
          <div className="row phone-copy">
            <code className="mono grow">{t.command}</code>
            <CopyButton action text={() => t.command} label={tr("コマンドをコピー", "Copy the command")} />
          </div>
          {t.state !== "ready" && (
            <div className="amber">
              {t.host
                ? tr(`HTTPS を許可すると、${t.host} が公開の証明書の記録に載り、消せません。知られたくない名前なら、先に Tailscale の管理画面で変えます`, `Allowing HTTPS puts ${t.host} in public certificate logs permanently. If you'd rather keep that name private, change it in the Tailscale admin console first`)
                : tr("HTTPS を許可すると、Mac の名前が公開の証明書の記録に載り、消せません。知られたくない名前なら、先に Tailscale の管理画面で変えます", "Allowing HTTPS puts your Mac's name in public certificate logs permanently. If you'd rather keep that name private, change it in the Tailscale admin console first")}
            </div>
          )}
          {t.state === "taken" && <div className="amber">{tr("Tailscale で、すでに別のものを開いています。実行すると yoke に置き換わります", "Tailscale is already serving something else. Running this replaces it with yoke")}</div>}
        </li>
        <li {...step(named)}>
          {t.host && !named && (
            <div className="row">
              <span className="grow">{tr(<>この Mac の名前は <span className="mono">{t.host}</span> です</>, <>This Mac is <span className="mono">{t.host}</span></>)}</span>
              <Button size="sm" onClick={() => save(t.host!).then(() => undefined)}>
                {tr("この名前で開く", "Use this name")}
              </Button>
            </div>
          )}
          <TextSetting label={tr("スマホで開く名前", "Name to open on your phone")} hint={tr("この名前で届いた要求だけを受けます", "yoke only accepts requests sent to this name")} mono placeholder="mac.example.ts.net" value={publicHost} onSave={(v) => save(v.trim())} />
        </li>
      </ol>
    </>
  );
}

/** 読み取りやすいよう、配色によらず白地に黒で、まわりに4マスの余白を置く */
function Qr({ size, path }: { size: number; path: string }) {
  const m = 4;
  return (
    <svg role="img" aria-label={tr("登録の画面を開く QR コード", "QR code that opens the registration page")} width={168} height={168} viewBox={`${-m} ${-m} ${size + 2 * m} ${size + 2 * m}`} shapeRendering="crispEdges" style={{ background: "#fff", flexShrink: 0 }}>
      <path d={path} fill="#000" />
    </svg>
  );
}
