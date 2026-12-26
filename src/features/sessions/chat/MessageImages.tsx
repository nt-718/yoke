import { useEffect, useState } from "react";
import { call } from "../../../shared/api/ipc";
import { Modal, Spinner } from "../../../shared/ui";
import { tr } from "../../../shared/i18n";
import { type ImageRef } from "./model";

/** 会話の画像の本体（data URL）。セッション・項目ごとに覚える（アプリの実行中だけ） */
const imageCache = new Map<string, string | null>();

/** ユーザーが添付した画像の縮小表示（DEC-20261128-chat-image-input）。本体は表示するときに読み、クリックで拡大する。 */
export function MsgImages({ runId, itemId, images }: { runId: string; itemId: string; images: ImageRef[] }) {
  const [big, setBig] = useState<string | null>(null);
  return (
    <div className="msg-images">
      {images.map((im) => (
        <MsgImage key={im.index} runId={runId} itemId={itemId} im={im} onOpen={setBig} />
      ))}
      {big && (
        <Modal title={tr("添付した画像", "Attached image")} onClose={() => setBig(null)} wide>
          <img className="msg-image-big" src={big} alt={tr("添付した画像", "Attached image")} />
        </Modal>
      )}
    </div>
  );
}

function MsgImage({ runId, itemId, im, onOpen }: { runId: string; itemId: string; im: ImageRef; onOpen: (src: string) => void }) {
  const key = `${runId}:${itemId}#${im.index}`;
  const [src, setSrc] = useState<string | null | undefined>(() => imageCache.get(key));
  useEffect(() => {
    if (!im.stored || src !== undefined) return;
    let stopped = false;
    call<{ mediaType: string; data: string }>("conversation_image", { runId, itemId, index: im.index })
      .then((d) => {
        // 表示はyokeが確かめた形式（PNG・JPEG・GIF・WebP）だけ
        const url = /^image\/(png|jpeg|gif|webp)$/.test(d.mediaType) ? `data:${d.mediaType};base64,${d.data}` : null;
        imageCache.set(key, url);
        if (!stopped) setSrc(url);
      })
      .catch(() => {
        imageCache.set(key, null);
        if (!stopped) setSrc(null);
      });
    return () => {
      stopped = true;
    };
  }, [key, im.stored, im.index, itemId, runId, src]);
  if (!im.stored || src === null) {
    return (
      <span className="msg-image msg-image-none" title={tr("大きすぎる・古い・表示できない形式の画像は表示しません", "Images that are too large, too old, or in an unsupported format aren't shown")}>
        {tr("画像", "Image")}
      </span>
    );
  }
  if (src === undefined) {
    return (
      <span className="msg-image msg-image-none">
        <Spinner />
      </span>
    );
  }
  return (
    <button className="msg-image" onClick={() => onOpen(src)} title={tr("クリックで拡大", "Click to enlarge")}>
      <img src={src} alt={tr(`添付した画像 ${im.index + 1}`, `Attached image ${im.index + 1}`)} />
    </button>
  );
}
