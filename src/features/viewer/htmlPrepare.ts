// HTMLファイルの表示（DEC-20261129-safe-html-view）の下ごしらえ。DOMParser（スクリプトの実行も読み込みもしない）で解析し、
// script・meta の http-equiv・base・入れ子の枠を取り除き、文書の先頭にCSPを入れる。
// 作業フォルダの中の画像は loadImage で読んで data URL にする（読み込みの副作用は呼び出し側に置く）。
import { classifyHtmlRef, HTML_PREVIEW_CSP, viewKindOf } from "./model";

const MAX_IMAGES = 60;

export interface Prepared {
  html: string;
  scripts: number;
  /** 読み込まなかった外部の画像・スタイル・埋め込み */
  external: number;
  /** 作業フォルダの中にあるが、表示できなかったもの（無い・大きすぎる・数が多すぎる・スタイルシート） */
  missing: number;
  links: number;
}

export async function prepareHtml(path: string, text: string, loadImage: (path: string) => Promise<{ mime: string; base64: string }>): Promise<Prepared> {
  const doc = new DOMParser().parseFromString(text, "text/html");
  let scripts = 0;
  let external = 0;
  let missing = 0;
  for (const el of doc.querySelectorAll("script")) {
    scripts++;
    el.remove();
  }
  // 自動の移動（refresh）・CSPの上書き・基準URLの変更をさせない
  for (const el of doc.querySelectorAll("meta[http-equiv], base")) el.remove();
  // 外部のスタイルシートは読み込まない（作業フォルダの中のものも今は対象外）
  for (const el of doc.querySelectorAll("link")) {
    const rel = (el.getAttribute("rel") ?? "").toLowerCase();
    if (/stylesheet|preload|prefetch|import|icon|manifest/.test(rel)) {
      if (rel.includes("stylesheet")) {
        const ref = classifyHtmlRef(path, el.getAttribute("href") ?? "");
        if (ref.kind === "file") missing++;
        else if (ref.kind === "external") external++;
      }
      el.remove();
    }
  }
  for (const el of doc.querySelectorAll("iframe, frame, object, embed")) {
    external++;
    el.remove();
  }
  // 画像：作業フォルダの中のものだけ埋め込む。外部のものは読み込まない（CSPでも止まる）
  const jobs: Promise<void>[] = [];
  for (const img of doc.querySelectorAll("img, image, source, video, audio")) {
    img.removeAttribute("srcset");
    const attr = img.hasAttribute("src") ? "src" : img.hasAttribute("href") ? "href" : img.hasAttribute("xlink:href") ? "xlink:href" : null;
    if (!attr) continue;
    const ref = classifyHtmlRef(path, img.getAttribute(attr) ?? "");
    if (ref.kind === "data" || ref.kind === "anchor") continue;
    img.removeAttribute(attr);
    if (ref.kind === "external") {
      external++;
      continue;
    }
    if (viewKindOf(ref.path) !== "image" || jobs.length >= MAX_IMAGES) {
      missing++;
      continue;
    }
    jobs.push(
      loadImage(ref.path)
        .then((r) => img.setAttribute(attr, `data:${r.mime};base64,${r.base64}`))
        .catch(() => void missing++),
    );
  }
  // リンクは yoke の中では開かない（文書側のスクリプトがないため、押されたことを知る手段がない）。行き先は title で見せる
  let links = 0;
  for (const a of doc.querySelectorAll("a[href], area[href]")) {
    const href = a.getAttribute("href") ?? "";
    if (classifyHtmlRef(path, href).kind === "anchor") continue;
    links++;
    a.removeAttribute("href");
    a.removeAttribute("target");
    if (!a.hasAttribute("title")) a.setAttribute("title", href);
    (a as HTMLElement).style.setProperty("cursor", "help");
  }
  for (const f of doc.querySelectorAll("form")) f.removeAttribute("action");
  await Promise.all(jobs);
  const meta = doc.createElement("meta");
  meta.setAttribute("http-equiv", "Content-Security-Policy");
  meta.setAttribute("content", HTML_PREVIEW_CSP);
  doc.head.prepend(meta);
  // doctype の有無で描き方（標準／互換モード）が変わるので、元のとおりにする
  const html = (doc.doctype ? "<!doctype html>\n" : "") + doc.documentElement.outerHTML;
  return { html, scripts, external, missing, links };
}
