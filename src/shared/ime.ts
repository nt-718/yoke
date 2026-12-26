// 日本語入力（IME）の変換中のキーかどうか。変換中の Esc は「変換の取り消し」、Enter は「確定」であって、
// ダイアログを閉じる・送信するキーではない（DEC-20261128-stress-free-usability）。WebKit は変換中の keydown で isComposing=true か
// keyCode 229 を返すため、両方を見る。React の合成イベントは nativeEvent を見る。

interface KeyLike {
  isComposing?: boolean;
  keyCode?: number;
  nativeEvent?: { isComposing?: boolean; keyCode?: number };
}

export function isImeComposing(e: KeyLike): boolean {
  const n = e.nativeEvent;
  return !!(e.isComposing || e.keyCode === 229 || n?.isComposing || n?.keyCode === 229);
}
