// 決める前に見てもらうもの（DEC-20261226-hand-off）：画像はその場で並べ、触れるデモはブラウザで、ほかのファイルは yoke の表示で開く。
// 担当の作業場所の中のファイルだけを読む（見える範囲は「ファイル」と同じ）。
import { useState } from "react";
import { call, errorMessage } from "../../shared/api/ipc";
import { useQuery } from "../../shared/api/useQuery";
import { notifyOnFail } from "../../shared/notify";
import { tr } from "../../shared/i18n";
import { Button, Loading, Tabs } from "../../shared/ui";
import { fileKindOf } from "../viewer/model";
import { openFileView } from "../workspace/actions";
import type { Ask } from "./active";

export function OpenItems({ ask }: { ask: Ask }) {
  const items = ask.open ?? [];
  const [at, setAt] = useState(0);
  if (items.length === 0 || !ask.runId) return null;
  const target = `run:${ask.runId}`;
  const images = items.filter((o) => fileKindOf(o.path) === "image");
  const files = items.filter((o) => fileKindOf(o.path) !== "image");
  const shown = images[Math.min(at, images.length - 1)];
  const open = (path: string) => openFileView(target, path);
  return (
    <div className="ask-open">
      {files.length > 0 && (
        <div className="row row-wrap">
          {files.map((o) =>
            fileKindOf(o.path) === "html" ? (
              <Button key={o.path} title={tr(`ブラウザで開きます：${o.path}`, `Opens in the browser: ${o.path}`)} onClick={() => notifyOnFail(call("open_in_app", { target, app: "default", kind: null, path: o.path }))}>
                {tr(`${o.label}をブラウザで開く`, `Open ${o.label} in the browser`)}
              </Button>
            ) : (
              <Button key={o.path} title={o.path} onClick={() => open(o.path)}>
                {tr(`${o.label}を開く`, `Open ${o.label}`)}
              </Button>
            ),
          )}
        </div>
      )}
      {shown && (
        <>
          {images.length > 1 && <Tabs tabs={images.map((o, i) => ({ id: String(i), label: o.label }))} value={String(images.indexOf(shown))} onChange={(v) => setAt(Number(v))} />}
          <Picture key={shown.path} target={target} path={shown.path} label={shown.label} onOpen={() => open(shown.path)} />
        </>
      )}
    </div>
  );
}

function Picture({ target, path, label, onOpen }: { target: string; path: string; label: string; onOpen: () => void }) {
  const q = useQuery([], () => call<any>("file_view", { target, path, knownRev: null }), [target, path]);
  const [broken, setBroken] = useState(false);
  if (q.error || broken) return <div className="file-note small">{q.error ? errorMessage(q.error) : tr("画像を表示できません", "Can't display the image")}</div>;
  if (!q.data) return <Loading />;
  return (
    <button className="ask-picture" onClick={onOpen} title={tr("大きく開く", "Open larger")}>
      <img src={`data:${q.data.mime};base64,${q.data.base64}`} alt={label} onError={() => setBroken(true)} />
    </button>
  );
}
