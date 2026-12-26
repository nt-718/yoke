// ヒント（DEC-20261206-keyboard-only-operation）：f（入力欄の外）または ⌘L（どこでも）で、画面上の押せる物すべてに記号を出し、打つとそれを押す。
// ⇧を押しながら打ち終えると⌘クリック（新しいタブで開く等）、⌥なら右クリックのメニュー。Esc でやめる。
// 各画面の部品には手を入れず、押せる物はDOMから探す（新しい画面にもそのまま効く）。
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { create } from "zustand";
import { NAV_ITEM, focusItem } from "../../shared/listnav";
import { dropWrappers, hintChar, hintHow, hintLabels, hintStep } from "../../shared/hints";

const useHints = create<{ open: boolean }>(() => ({ open: false }));

export function toggleHints() {
  useHints.setState((s) => ({ open: !s.open }));
}

export function closeHints() {
  if (useHints.getState().open) useHints.setState({ open: false });
}

/** 押せる物（クリックで動く物）。最後の行は一覧の項目（listnav と同じ） */
const CLICKABLE = [
  "a[href]",
  "button",
  "summary",
  "select",
  "textarea",
  "input:not([type='hidden'])",
  "[contenteditable='']",
  "[contenteditable='true']",
  "[role='button']",
  "[role='link']",
  "[role='tab']",
  "[role='menuitem']",
  "[role='menuitemcheckbox']",
  "[role='menuitemradio']",
  "[role='option']",
  "[role='checkbox']",
  "[role='switch']",
  "[role='radio']",
  "[role='treeitem']",
  "[tabindex]:not([tabindex='-1'])",
  ".xterm",
  NAV_ITEM,
].join(", ");

/** 押さずにフォーカスだけ移す物（文字の入力欄・選択欄・境目。境目は矢印キーで大きさを変える） */
const FOCUS_ONLY = [
  "input:not([type='checkbox']):not([type='radio']):not([type='button']):not([type='submit']):not([type='reset']):not([type='file']):not([type='color'])",
  "textarea",
  "select",
  "[contenteditable='']",
  "[contenteditable='true']",
  "[role='separator']",
].join(", ");

interface Target {
  el: HTMLElement;
  label: string;
  x: number;
  y: number;
}

function disabled(el: HTMLElement): boolean {
  return (el as HTMLButtonElement).disabled === true || el.getAttribute("aria-disabled") === "true" || !!el.closest("[inert], .hints");
}

/**
 * 表示倍率（設定の「表示倍率」は body の CSS zoom）。WebKit では getBoundingClientRect が倍率をかける前の単位で返り、
 * elementFromPoint・マウスのイベントの座標は画面の単位なので、rect に掛ける倍率（k）と、body の中に描く記号の位置を割る倍率（z）を分けて持つ。
 */
function zoomOf(): { z: number; k: number } {
  const z = parseFloat(getComputedStyle(document.body).zoom);
  if (!Number.isFinite(z) || z <= 0 || z === 1) return { z: 1, k: 1 };
  const unscaled = Math.abs(document.body.getBoundingClientRect().width * z - document.documentElement.clientWidth) < 2;
  return { z, k: unscaled ? z : 1 };
}

interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

/** 画面の単位の位置と大きさ */
function boxOf(el: Element, k: number): Box {
  const r = el.getBoundingClientRect();
  return { left: r.left * k, top: r.top * k, right: r.right * k, bottom: r.bottom * k, width: r.width * k, height: r.height * k };
}

/** 見えている物の、記号を置く位置（画面の単位。画面内で、ほかの物に隠れていない所）。見えていなければ null */
function visibleAt(el: HTMLElement, r: Box): { x: number; y: number } | null {
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  if (r.width < 2 || r.height < 2 || r.bottom <= 0 || r.right <= 0 || r.top >= vh || r.left >= vw) return null;
  const left = Math.max(r.left, 0);
  const top = Math.max(r.top, 0);
  const right = Math.min(r.right, vw);
  const bottom = Math.min(r.bottom, vh);
  // 真ん中・左上・右下のどれかで、いちばん上にあるのがこの物（かその中身）なら見えている。モーダルの下・スクロールの外は除く
  const pts: [number, number][] = [
    [(left + right) / 2, (top + bottom) / 2],
    [left + 2, top + 2],
    [right - 2, bottom - 2],
  ];
  const hits = pts.map(([x, y]) => {
    const hit = document.elementFromPoint(x, y);
    return !!hit && (hit === el || el.contains(hit));
  });
  if (!hits.some(Boolean)) return null;
  // 記号は見えている所に置く：左上 → 真ん中 → 右下。細い物（境目など）は真ん中（左上だとほかの記号に隠れる）
  const center = { x: (left + right) / 2 - 10, y: (top + bottom) / 2 - 8 };
  if (right - left < 12 || bottom - top < 12) return center;
  if (hits[1]) return { x: left, y: top };
  if (hits[0]) return center;
  return { x: right - 24, y: bottom - 16 };
}

/** 押せる物を、DOMの並び順（サイドメニュー→本体→メニュー・ダイアログ）で集める */
export function collectTargets(): Omit<Target, "label">[] {
  const { k } = zoomOf();
  const found: { el: HTMLElement; r: Box; at: { x: number; y: number } }[] = [];
  const seen = new Set<HTMLElement>();
  const add = (el: HTMLElement) => {
    if (seen.has(el)) return;
    seen.add(el);
    if (disabled(el)) return;
    // 端末の中身（xterm が使う入力欄など）は端末そのもので代表する
    const term = el.closest(".xterm");
    if (term && term !== el) return;
    const r = boxOf(el, k);
    const at = visibleAt(el, r);
    if (at) found.push({ el, r, at });
  };
  const all = document.body.getElementsByTagName("*");
  const pointer = new Map<Element, boolean>();
  const isPointer = (el: Element | null): boolean => {
    if (!el) return false;
    let v = pointer.get(el);
    if (v === undefined) {
      v = getComputedStyle(el).cursor === "pointer";
      pointer.set(el, v);
    }
    return v;
  };
  for (let i = 0; i < all.length; i++) {
    const el = all[i];
    if (!(el instanceof HTMLElement)) continue;
    if (el.matches(CLICKABLE)) {
      add(el);
      continue;
    }
    // クリックで動く div・span（React の onClick）は、役割がなくても指の形のカーソルで見分ける。
    // カーソルは中身に引き継がれるので、親が指の形でないものだけを候補にする
    if (el.closest(".xterm, .hints")) continue;
    const r = boxOf(el, k);
    if (r.width < 2 || r.height < 2 || r.bottom <= 0 || r.top >= window.innerHeight) continue;
    if (isPointer(el) && !isPointer(el.parentElement)) add(el);
  }
  // 候補の中に入っている候補（祖先をたどって探す）
  const index = new Map(found.map((f, i) => [f.el as Element, i]));
  const parents = found.map(({ el }) => {
    const out: number[] = [];
    for (let p = el.parentElement; p; p = p.parentElement) {
      const j = index.get(p);
      if (j !== undefined) out.push(j);
    }
    return out;
  });
  const keep = dropWrappers(
    found.map(({ r }) => ({ left: r.left, top: r.top, width: r.width, height: r.height })),
    parents,
  );
  return keep.map((i) => ({ el: found[i].el, x: found[i].at.x, y: found[i].at.y }));
}

function focusFor(el: HTMLElement) {
  if (el.matches(NAV_ITEM)) focusItem(el);
  else if (el.tabIndex >= 0) el.focus({ preventScroll: true });
}

/** マウスで押したのと同じ順にイベントを送る（ペインのフォーカス・メニューの開閉などが同じように動く） */
export function activate(el: HTMLElement, how: "click" | "new" | "menu") {
  if (!el.isConnected) return;
  const r = boxOf(el, zoomOf().k);
  const x = Math.max(0, Math.min(window.innerWidth - 1, r.left + Math.min(r.width / 2, 24)));
  const y = Math.max(0, Math.min(window.innerHeight - 1, r.top + r.height / 2));
  const base = { bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y, screenX: x, screenY: y, metaKey: how === "new" };
  if (how === "menu") {
    el.dispatchEvent(new MouseEvent("contextmenu", { ...base, button: 2, buttons: 2 }));
    return;
  }
  if (el.matches(".xterm")) {
    el.querySelector<HTMLElement>("textarea")?.focus();
    return;
  }
  if (el.matches(FOCUS_ONLY)) {
    el.focus();
    return;
  }
  const ptr = { ...base, pointerId: 1, pointerType: "mouse", isPrimary: true, button: 0 };
  el.dispatchEvent(new PointerEvent("pointerdown", { ...ptr, buttons: 1 }));
  el.dispatchEvent(new MouseEvent("mousedown", { ...base, button: 0, buttons: 1 }));
  focusFor(el);
  el.dispatchEvent(new PointerEvent("pointerup", { ...ptr, buttons: 0 }));
  el.dispatchEvent(new MouseEvent("mouseup", { ...base, button: 0, buttons: 0 }));
  el.dispatchEvent(new MouseEvent("click", { ...base, button: 0, buttons: 0, detail: 1 }));
}

const MODIFIERS = new Set(["Shift", "Alt", "Meta", "Control", "CapsLock", "Fn"]);

export function HintHost() {
  const open = useHints((s) => s.open);
  const [targets, setTargets] = useState<Target[] | null>(null);
  const [typed, setTyped] = useState("");
  const typedRef = useRef("");
  const prevFocus = useRef<HTMLElement | null>(null);

  useLayoutEffect(() => {
    if (!open) {
      setTargets(null);
      setTyped("");
      typedRef.current = "";
      return;
    }
    const found = collectTargets();
    if (found.length === 0) {
      closeHints();
      return;
    }
    // 入力欄・端末から呼んだとき、打った記号が入力に入らない（日本語入力も始まらない）よう、フォーカスを外しておく
    const prev = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : null;
    prevFocus.current = prev;
    prev?.blur();
    const labels = hintLabels(found.length);
    setTargets(found.map((t, i) => ({ ...t, label: labels[i] })));
  }, [open]);

  useEffect(() => {
    if (!targets) return;
    const labels = targets.map((t) => t.label);
    const cancel = (restore: boolean) => {
      closeHints();
      const p = prevFocus.current;
      if (restore && p?.isConnected) p.focus({ preventScroll: true });
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing || MODIFIERS.has(e.key)) return;
      // ⌘・⌃の付いたキー（⌘L 以外）は、ヒントをやめてそのまま通す
      if ((e.metaKey || e.ctrlKey) && e.code !== "KeyL") {
        cancel(false);
        return;
      }
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === "Escape" || (e.code === "KeyL" && e.metaKey)) return cancel(true);
      if (e.key === "Backspace") {
        typedRef.current = typedRef.current.slice(0, -1);
        setTyped(typedRef.current);
        return;
      }
      const ch = hintChar(e);
      if (!ch) return;
      const step = hintStep(labels, typedRef.current, ch);
      if (step.type === "narrow") {
        typedRef.current = step.typed;
        setTyped(step.typed);
      } else if (step.type === "hit") {
        closeHints();
        activate(targets[step.index].el, hintHow(e));
      }
    };
    const close = () => cancel(false);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    window.addEventListener("wheel", close, { passive: true });
    window.addEventListener("mousedown", close, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("wheel", close);
      window.removeEventListener("mousedown", close, true);
    };
  }, [targets]);

  if (!targets) return null;
  // 記号は body（表示倍率の zoom が掛かる）の中に描くので、画面の単位の位置を倍率で割る
  const { z } = zoomOf();
  return createPortal(
    <div className="hints" aria-hidden="true">
      {targets
        .filter((t) => t.label.startsWith(typed))
        .map((t) => (
          <span key={t.label} className="hint" style={{ left: Math.min(t.x, window.innerWidth - 10 * t.label.length - 8) / z, top: t.y / z }}>
            <span className="hint-typed">{typed}</span>
            {t.label.slice(typed.length)}
          </span>
        ))}
    </div>,
    document.body,
  );
}
