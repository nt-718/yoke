// HTMLファイルの表示（DEC-20261129-safe-html-view）。中身は信頼しない表示データなので、スクリプトは動かさない。
// - sandbox の iframe（allow-scripts なし）に srcdoc で渡す。さらに文書の先頭にCSPを入れ、外部への読み込みを止める。
// - 下ごしらえは htmlPrepare.ts（script 等を取り除き、作業フォルダの中の画像は data URL にして埋め込む）。
// - allow-same-origin は、書き換えで読み直したときにスクロール位置を戻すため（スクリプトが動かないので文書側からは何もできない）。
import { useEffect, useRef, useState } from "react";
import { call } from "../../shared/api/ipc";
import { Loading } from "../../shared/ui";
import { prepareHtml, type Prepared } from "./htmlPrepare";
import { tr } from "../../shared/i18n";

export function HtmlView({ target, path, text }: { target: string; path: string; text: string }) {
  const [prepared, setPrepared] = useState<Prepared | null>(null);
  const [error, setError] = useState<string | null>(null);
  const frame = useRef<HTMLIFrameElement>(null);
  const scroll = useRef<{ x: number; y: number } | null>(null);
  useEffect(() => {
    let alive = true;
    prepareHtml(path, text, (p) => call<{ mime: string; base64: string }>("file_view", { target, path: p, knownRev: null }))
      .then((p) => {
        if (!alive) return;
        // 読み直す前の位置を覚えておき、描き終えたら戻す
        const w = frame.current?.contentWindow;
        if (w) scroll.current = { x: w.scrollX, y: w.scrollY };
        setError(null);
        setPrepared(p);
      })
      .catch((e) => alive && setError(tr(`HTMLを表示できません（${String((e as Error)?.message ?? e).slice(0, 200)}）`, `Can't display the HTML (${String((e as Error)?.message ?? e).slice(0, 200)})`)));
    return () => {
      alive = false;
    };
  }, [target, path, text]);
  const onLoad = () => {
    const s = scroll.current;
    scroll.current = null;
    if (s) frame.current?.contentWindow?.scrollTo(s.x, s.y);
  };
  if (error) return <div className="file-note" role="alert">{error}</div>;
  if (!prepared) return <Loading label={tr("HTMLを準備中", "Preparing HTML")} />;
  const notes = [
    prepared.scripts > 0 && tr(`スクリプト停止 ${prepared.scripts}`, `Scripts blocked ${prepared.scripts}`),
    prepared.external > 0 && tr(`外部停止 ${prepared.external}`, `External blocked ${prepared.external}`),
    prepared.missing > 0 && tr(`欠落 ${prepared.missing}`, `Missing ${prepared.missing}`),
    prepared.links > 0 && tr(`リンク無効 ${prepared.links}`, `Links disabled ${prepared.links}`),
  ].filter(Boolean);
  return (
    <div className="html-view">
      {notes.length > 0 && (
        <div className="html-notes dim small" title={tr("すべて動かすときは「ブラウザ」で開いてください", "To run everything, open it with Browser")}>
          {notes.join(tr(" ・ ", " · "))}
        </div>
      )}
      <iframe ref={frame} className="html-frame" title={path} sandbox="allow-same-origin" referrerPolicy="no-referrer" srcDoc={prepared.html} onLoad={onLoad} />
    </div>
  );
}
