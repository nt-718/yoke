import { createElement as h, Fragment } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { unified } from 'unified';
import remarkParse from 'remark-parse';
import GithubSlugger from 'github-slugger';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { dirname, extname, join, posix, resolve, sep } from 'node:path';
import { primaryRoutes, primarySources, labels, navigation, annotations } from '../../docs/site/config.mjs';
import photoManifest from '../../docs/screenshots/manifest.json' with { type: 'json' };
import { DecisionGuide, RegionMap, documentCategories, documentStates, localized, libraryHtml, readingMetadata } from './docs-reading.mjs';

const parser = unified().use(remarkParse).use(remarkGfm);
const kinds = ['home', 'usage', 'architecture', 'catalog'];
const mediaTypes = new Set(['.png', '.jpg', '.jpeg', '.gif', '.svg', '.webp', '.mmd']);
const escape = (value) => String(value).replace(/[&<>"']/g, (char) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[char]);
const plain = (node) => node.value ?? node.alt ?? (node.children ?? []).map(plain).join('');
const stripped = (text) => text.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n/, '');
const relativeUrl = (from, target) => encodeURI(posix.relative(posix.dirname(from), target));
const walk = (node, fn) => { fn(node); for (const child of node.children ?? []) walk(child, fn); };

export function documentationSources(root) {
  const result = [];
  const scan = (dir) => {
    for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
      if (['site', 'reports', 'html'].includes(entry.name)) continue;
      const path = posix.join(dir, entry.name);
      if (entry.isDirectory()) scan(path);
      else if (entry.isFile() && entry.name.endsWith('.md')) result.push(path);
    }
  };
  scan('docs');
  for (const file of ['README.md', 'README.en.md', 'CONTRIBUTING.md', 'CONTRIBUTING.en.md', 'SECURITY.md', 'THIRD_PARTY_NOTICES.md', 'IMPLEMENTATION_STATUS.md', 'verification/lean/README.md', 'docs/site/README.md', 'docs/reports/2026-12-12-oss-documentation-audit.md']) {
    if (existsSync(join(root, file))) result.push(file);
  }
  return result.sort();
}

export function describePage(source, markdown) {
  const ast = parser.parse(stripped(markdown));
  const slugger = new GithubSlugger();
  const headings = [];
  walk(ast, (node) => {
    if (node.type === 'heading') headings.push({ depth: node.depth, text: plain(node), id: slugger.slug(plain(node)) });
  });
  const lang = source.endsWith('.en.md') ? 'en' : 'ja';
  const kind = kinds[primarySources[lang].indexOf(source)] ?? 'reference';
  const intro = ast.children.find((node) => node.type === 'paragraph' && node.children.some((child) => child.type === 'text' && child.value.length > 30));
  return {
    source, markdown: stripped(markdown), lang, kind, headings,
    route: primaryRoutes[source] ?? 'reference/' + source.replace(/\.md$/, '.html'),
    title: headings[0]?.text ?? source,
    description: intro ? plain(intro).slice(0, 180) : headings[0]?.text ?? source,
    text: ast.children.map(plain).join('\n'),
    ...readingMetadata(source, markdown, ast, headings),
  };
}

// Only documentation/media are copied. Code links point to the repository.
export function resolveDocumentationUrl(url, page, pages, assets, root, repository) {
  if (/^(?:https?:|mailto:)/i.test(url) || url.startsWith('#')) return url;
  if (/^[a-z][a-z0-9+.-]*:/i.test(url) || url.startsWith('//') || url.startsWith('/')) return '';
  const match = url.match(/^([^?#]*)([^#]*)(#.*)?$/);
  const path = decodeURIComponent(match[1]);
  const suffix = (match[2] ?? '') + (match[3] ?? '');
  if (!path) return suffix;
  const source = posix.normalize(posix.join(posix.dirname(page.source), path));
  if (source === '..' || source.startsWith('../')) throw new Error(page.source + ': link escapes repository: ' + url);
  const target = pages.get(source);
  if (target) return relativeUrl(page.route, target.route) + suffix;
  if (['docs/index.html', 'docs/html', 'docs/html/'].includes(source)) return relativeUrl(page.route, 'index.html') + suffix;
  if (source.startsWith('docs/html/')) return relativeUrl(page.route, source.slice('docs/html/'.length)) + suffix;
  const fullPath = join(root, source);
  if (!existsSync(fullPath)) throw new Error(page.source + ': missing link target: ' + url);
  if ((mediaTypes.has(extname(source).toLowerCase()) || source === 'docs/screenshots/manifest.json') && statSync(fullPath).isFile()) {
    const output = 'media/' + source;
    assets.set(output, source);
    return relativeUrl(page.route, output) + suffix;
  }
  const type = statSync(fullPath).isDirectory() ? 'tree' : 'blob';
  return repository + '/' + type + '/main/' + encodeURI(source) + suffix;
}

function remarkPresentation(page) {
  return () => (tree) => {
    const slugger = new GithubSlugger();
    let firstParagraph = true;
    let currentHeading = '';
    for (const node of tree.children) {
      node.data ??= {};
      node.data.hProperties ??= {};
      if (node.type === 'heading') {
        node.data.hProperties.id = slugger.slug(plain(node));
        currentHeading = plain(node);
      }
      if (node.type === 'paragraph' && firstParagraph && !node.children.every((child) => child.type === 'link' || child.type === 'text' && child.value.trim() === '')) {
        node.data.hProperties.className = 'page-intro';
        firstParagraph = false;
      }
      if (node.type === 'paragraph' && node.children.length === 1 && node.children[0].type === 'link' && ['English', '日本語'].includes(plain(node))) node.data.hProperties.className = 'source-language-switch';
      if (page.kind === 'home' && node.type === 'paragraph' && node.children.filter((child) => child.type === 'link').length === 2 && !node.children.some((child) => child.type === 'image')) {
        node.data.hProperties.className = 'hero-actions';
      }
      if (node.type === 'list' && ['目的から探す', 'Find your starting point'].includes(currentHeading)) node.data.hProperties.className = 'link-cards';
    }
  };
}

export function renderMarkdown(page, pages, assets, root, repository) {
  const t = labels[page.lang];
  let regionMapAdded = false;
  const doc = (source) => relativeUrl(page.route, pages.get(source).route);
  const heading = (tag) => ({ node, children, ...props }) => h(tag, props, children,
    h('a', { className: 'heading-anchor', href: '#' + props.id, 'aria-label': plainText(children) + ' — ' + t.onPage }, '#'));
  const components = {
    h1: ({ node, children, ...props }) => page.kind === 'home' ? h('h1', props,
      ...page.title.split(/(?<=[、,])\s*/).map((line, index) => h('span', { className: 'hero-title-line', key: index }, line))) :
      h(Fragment, null, h('h1', props, children), page.decision ? h(DecisionGuide, { page, doc }) : null),
    h2: heading('h2'), h3: heading('h3'),
    p: ({ node, children, ...props }) => {
      const image = node.children.length === 1 && node.children[0].tagName === 'img' ? node.children[0] : null;
      if (!image) return h('p', props, children);
      const { src, alt } = image.properties;
      const screenshot = String(src).includes('/screenshots/');
      const info = photoManifest[posix.basename(String(src))];
      if (screenshot && !info) throw new Error(page.source + ': screenshot needs capture metadata: ' + src);
      const markers = page.kind === 'usage' ? annotations[posix.basename(String(src))] ?? [] : [];
      const figure = h('figure', { className: screenshot ? 'media screenshot' : 'media diagram' },
        h('a', { className: 'media-link', href: src, 'data-lightbox': '', 'aria-label': t.expand + ': ' + alt },
          children,
          ...markers.map((marker, index) => h('span', {
            className: 'annotation', key: index, 'aria-hidden': true,
            style: { left: marker.x + '%', top: marker.y + '%' },
          }, index + 1)),
          h('span', { className: 'expand-badge', 'aria-hidden': true }, '↗ ', t.zoomHint)),
        h('figcaption', null, h('span', null, alt), screenshot ? h('small', null,
          page.lang === 'ja' ? '参考画面 · ' + info.date + '撮影 · 架空のデモデータ' : 'Reference screenshot · ' + info.date + ' · Fictional demo data · Japanese UI') : null));
      if (screenshot && !regionMapAdded && page.category === 'components') {
        regionMapAdded = true;
        return h(Fragment, null, figure, h(RegionMap, { page }));
      }
      return figure;
    },
    img: ({ node, ...props }) => {
      const info = photoManifest[posix.basename(String(props.src))];
      return h('img', { ...props, loading: 'lazy', decoding: 'async', ...(info ? { width: info.width, height: info.height } : {}) });
    },
    table: ({ node, children, ...props }) => h('div', { className: 'table-scroll', tabIndex: 0, role: 'region', 'aria-label': page.lang === 'ja' ? '表（横にスクロールできます）' : 'Table (scroll horizontally)' }, h('table', props, children)),
  };
  return renderToStaticMarkup(h(Markdown, {
    remarkPlugins: [remarkGfm, remarkPresentation(page)], components, skipHtml: true,
    urlTransform: (url) => resolveDocumentationUrl(url, page, pages, assets, root, repository),
  }, page.markdown));
}

function plainText(children) {
  return (Array.isArray(children) ? children : [children]).map((child) => typeof child === 'string' ? child : child?.props ? plainText(child.props.children) : '').join('');
}

function pageHtml(page, pages, assets, root, repository, version) {
  const t = labels[page.lang];
  const href = (target) => relativeUrl(page.route, target);
  const doc = (source) => href(pages.get(source).route);
  const navSources = primarySources[page.lang];
  const primaryLabels = [t.home, t.usage, t.architecture, t.catalog];
  const item = (source, label, className = '') => '<a class="' + className + (source === page.source ? ' active' : '') + '" href="' + doc(source) + '"' + (source === page.source ? ' aria-current="page"' : '') + '>' + escape(label) + '</a>';
  const nav = navigation.map((group) => '<div class="nav-group"><p class="nav-label">' + escape(group.title[page.lang === 'ja' ? 0 : 1]) + '</p>' + group.items.map(([key, ja, en]) => {
    const source = kinds.includes(key) ? navSources[kinds.indexOf(key)] : key === 'contributing' ? 'CONTRIBUTING' + (page.lang === 'en' ? '.en' : '') + '.md' : key;
    return item(source, page.lang === 'ja' ? ja : en, 'nav-link');
  }).join('') + '</div>').join('');
  const other = primarySources[page.lang === 'ja' ? 'en' : 'ja'];
  const counterpart = page.kind !== 'reference' ? other[kinds.indexOf(page.kind)] :
    page.lang === 'en' ? page.source.replace('.en.md', '.md') : page.source.replace(/\.md$/, '.en.md');
  const hasCounterpart = pages.has(counterpart);
  const languageLink = doc(hasCounterpart ? counterpart : other[0]);
  const languageLabel = page.lang === 'en' ? '日本語' : hasCounterpart ? 'English' : 'English home';
  const title = page.kind === 'home' ? t.home : page.title;
  const eyebrow = page.kind === 'home' ? 'YOKE / DOCUMENTATION' : page.kind === 'usage' ? 'GUIDE / 01' : page.kind === 'architecture' ? 'DESIGN / 02' : 'REFERENCE';
  const pagerIndex = kinds.indexOf(page.kind);
  const pager = (direction, index) => index >= 0 && index < navSources.length ?
    '<a class="pager-link" href="' + doc(navSources[index]) + '"><small>' + (direction === 'previous' ? '← ' + t.previous : t.next + ' →') + '</small><span>' + escape(primaryLabels[index]) + '</span></a>' : '<span></span>';
  const toc = page.headings.filter((heading) => heading.depth === 2 || heading.depth === 3).map((heading) =>
    '<a class="toc-link depth-' + heading.depth + '" href="#' + escape(heading.id) + '">' + escape(heading.text) + '</a>').join('');
  const scriptData = escape(JSON.stringify({
    source: href('assets/search-index.js'), base: href('index.html').replace(/index\.html$/, ''), lang: page.lang,
    ...Object.fromEntries(['searchStart', 'searchEmpty', 'searchError', 'searchLoading', 'results', 'copy', 'copied', 'copyError', 'zoomActual', 'zoomFit', 'filterTable', 'filterPlaceholder', 'matchingRows'].map((key) => [key, t[key]])),
  }));
  return '<!doctype html>\n<html lang="' + page.lang + '"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">' +
    '<title>' + escape(title) + ' · yoke docs</title><meta name="description" content="' + escape(page.description) + '">' +
    '<meta name="color-scheme" content="light"><link rel="icon" href="' + href('assets/favicon.svg') + '" type="image/svg+xml">' +
    '<link rel="stylesheet" href="' + href('assets/styles.css') + '"><script src="' + href('assets/client.js') + '" defer></script></head>' +
    '<body class="page-' + page.kind + ' category-' + page.category + '" data-docs="' + scriptData + '"><a class="skip-link" href="#main-content">' + t.skip + '</a>' +
    '<header class="site-header"><a class="brand" href="' + doc(navSources[0]) + '"><span class="brand-mark" aria-hidden="true">y</span><strong>yoke</strong><span class="brand-divider">/</span><span class="brand-docs">docs</span></a>' +
    '<nav class="header-nav" aria-label="' + t.menu + '">' + navSources.map((source, i) => item(source, primaryLabels[i])).join('') + '</nav>' +
    '<div class="header-actions"><button type="button" class="search-trigger" data-search-open><span aria-hidden="true">⌕</span> ' + t.search + '<kbd>⌘ K</kbd></button>' +
    '<a class="language-link" href="' + languageLink + '" lang="' + (page.lang === 'ja' ? 'en' : 'ja') + '">' + languageLabel + '</a>' +
    '<a class="github-link" href="' + repository + '">GitHub ↗</a></div></header>' +
    '<div class="site-layout"><aside class="sidebar"><details class="mobile-menu"><summary>' + t.menu + '<span aria-hidden="true">＋</span></summary><nav>' + nav + '</nav></details>' +
    '<nav class="desktop-menu" aria-label="' + t.menu + '">' + nav + '</nav><div class="sidebar-footer"><span class="version-dot"></span> v' + escape(version) + '<span>macOS / Apple Silicon</span></div></aside>' +
    '<main id="main-content" tabindex="-1"><div class="page-meta"><span>' + eyebrow + '</span><a href="' + repository + '/blob/main/' + encodeURI(page.source) + '">' + t.source + ' ↗</a></div>' +
    (page.kind === 'reference' ? '<div class="reference-context"><a href="' + doc(navSources[3]) + '?category=' + page.category + '">' + escape(localized(documentCategories[page.category], page.lang)) + '</a><span class="state-badge state-' + page.state + '">' + escape(localized(documentStates[page.state], page.lang)) + '</span></div>' : '') +
    (page.notice ? '<p class="document-notice">' + escape(localized(page.notice, page.lang)) + '</p>' : '') +
    '<article class="prose">' + renderMarkdown(page, pages, assets, root, repository) + '</article>' +
    libraryHtml(page, pages, doc) +
    (pagerIndex >= 0 ? '<nav class="page-pager" aria-label="' + t.menu + '">' + pager('previous', pagerIndex - 1) + pager('next', pagerIndex + 1) + '</nav>' : '') +
    '<footer class="page-footer"><span>yoke <span aria-hidden="true">/</span> ' + t.footer + '</span><a href="#main-content">' + t.backTop + ' ↑</a></footer></main>' +
    '<aside class="toc"><p class="nav-label">' + t.onPage + '</p><nav>' + toc + '</nav></aside></div>' +
    '<dialog class="search-dialog" aria-labelledby="search-title"><div class="dialog-header"><label id="search-title" for="docs-search">' + t.search + '</label><button type="button" data-dialog-close aria-label="' + t.close + '">Esc</button></div>' +
    '<input id="docs-search" type="search" placeholder="' + t.searchHint + '" autocomplete="off"><p class="search-status" aria-live="polite">' + t.searchStart + '</p><ol class="search-results"></ol></dialog>' +
    '<dialog class="image-dialog" aria-label="' + t.expand + '"><div class="image-toolbar"><button type="button" data-image-zoom aria-pressed="false">' + t.zoomActual + '</button><button type="button" class="image-close" data-dialog-close>' + t.close + ' ×</button></div><div class="image-viewport"><img alt=""></div><p class="image-description"></p></dialog>' +
    '</body></html>\n';
}

export function buildDocumentation(root, output) {
  root = resolve(root); output = resolve(output);
  // Callers own the output directory. Never recursively delete a caller-supplied path.
  mkdirSync(output, { recursive: true });
  const packageInfo = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
  const repository = packageInfo.repository.url.replace(/\.git$/, '');
  const pages = new Map(documentationSources(root).map((source) => [source, describePage(source, readFileSync(join(root, source), 'utf8'))]));
  const assets = new Map();
  const write = (path, content) => { mkdirSync(dirname(join(output, path)), { recursive: true }); writeFileSync(join(output, path), content); };
  const copy = (source, target) => { mkdirSync(dirname(join(output, target)), { recursive: true }); copyFileSync(join(root, source), join(output, target)); };
  for (const page of pages.values()) {
    write(page.route, pageHtml(page, pages, assets, root, repository, packageInfo.version));
  }
  for (const [target, source] of assets) copy(source, target);
  for (const name of ['styles.css', 'client.js', 'favicon.svg']) copy('docs/site/' + name, 'assets/' + name);
  const search = [...pages.values()].map(({ title, route, text, lang, kind, headings }) => ({ title, route, text, lang, kind, headings: headings.map((heading) => heading.text).join(' ') }));
  write('assets/search-index.js', 'window.yokeDocsIndex=' + JSON.stringify(search).replace(/</g, '\\u003c') + ';\n');
  return { pages: [...pages.values()], output };
}

export async function validateDocumentation({ pages, output }) {
  const { JSDOM } = await import('jsdom');
  const failures = [];
  let links = 0;
  const ids = new Map();
  for (const page of pages) {
    const document = new JSDOM(readFileSync(join(output, page.route), 'utf8'));
    if (page.decision && !document.window.document.querySelector('.decision-guide')) failures.push(page.route + ': decision reading guide missing');
    if (page.category === 'components' && /\d\d-/.test(page.source) && !document.window.document.querySelector('.region-map')) failures.push(page.route + ': component region map missing');
    if (page.kind === 'reference' && /^docs\/\d\d-/.test(page.source) && !document.window.document.querySelector('.diagram img')) failures.push(page.route + ': specification overview diagram missing');
    const found = new Set();
    for (const element of document.window.document.querySelectorAll('[id]')) {
      if (found.has(element.id)) failures.push(page.route + ': duplicate id ' + element.id);
      found.add(element.id);
    }
    ids.set(page.route, found);
    document.window.close();
  }
  for (const page of pages) {
    const dom = new JSDOM(readFileSync(join(output, page.route), 'utf8'));
    for (const node of dom.window.document.querySelectorAll('a[href], img[src], script[src], link[href]')) {
      const url = node.getAttribute('href') ?? node.getAttribute('src');
      // The image viewer gets its source only when it is opened.
      if (!url || /^(?:https?:|mailto:)/.test(url)) continue;
      try {
        const parsed = new URL(url, 'https://docs.invalid/' + page.route);
        const target = decodeURIComponent(parsed.pathname).slice(1);
        const file = resolve(output, target);
        if (!file.startsWith(output + sep) || !existsSync(file)) throw new Error('missing local target ' + url);
        if (parsed.hash && target.endsWith('.html') && !ids.get(target)?.has(decodeURIComponent(parsed.hash.slice(1)))) throw new Error('missing heading ' + url);
        links++;
      } catch (error) { failures.push(page.route + ': ' + error.message); }
    }
    dom.window.close();
  }
  return { links, failures };
}
