import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { JSDOM } from 'jsdom';
import { describePage, renderMarkdown, resolveDocumentationUrl, validateDocumentation } from '../lib/docs-site.mjs';

test('documentation routes preserve Japanese anchors across nested pages and languages', () => {
  const ja = describePage('docs/22-usage.md', '# 使い方\n## 会話\n## 会話\n');
  const en = describePage('docs/22-usage.en.md', '# User guide\n');
  const reference = describePage('docs/components/INDEX.md', '# Components\n');
  const pages = new Map([ja, en, reference].map((page) => [page.source, page]));
  assert.deepEqual(ja.headings.map((heading) => heading.id), ['使い方', '会話', '会話-1']);
  assert.equal(resolveDocumentationUrl('../22-usage.md#会話-1', reference, pages, new Map(), '/unused', 'https://example.com/repo'), '../../../usage.html#会話-1');
  assert.equal(resolveDocumentationUrl('22-usage.en.md', ja, pages, new Map(), '/unused', 'https://example.com/repo'), 'en/usage.html');
  assert.equal(resolveDocumentationUrl('22-usage.md', en, pages, new Map(), '/unused', 'https://example.com/repo'), '../usage.html');
  assert.equal(resolveDocumentationUrl('html/index.html', ja, pages, new Map(), '/unused', ''), 'index.html');
  assert.equal(resolveDocumentationUrl('html/', ja, pages, new Map(), '/unused', ''), 'index.html');
  assert.equal(resolveDocumentationUrl('index.html', ja, pages, new Map(), '/unused', ''), 'index.html');
  assert.equal(resolveDocumentationUrl('html/documents.html?category=components', ja, pages, new Map(), '/unused', ''), 'documents.html?category=components');
  assert.equal(resolveDocumentationUrl('javascript:alert(1)', ja, pages, new Map(), '/unused', ''), '');
  assert.equal(resolveDocumentationUrl('//external.example/tracker', ja, pages, new Map(), '/unused', ''), '');
  assert.throws(() => resolveDocumentationUrl('../../outside.md', ja, pages, new Map(), '/unused', ''), /escapes repository/);
});

test('rendered Markdown escapes executable content and keeps tables, code, and accessible screenshots', () => {
  const root = mkdtempSync(join(tmpdir(), 'yoke-docs-render-'));
  try {
    mkdirSync(join(root, 'docs/screenshots'), { recursive: true });
    writeFileSync(join(root, 'docs/screenshots/01-dashboard.png'), '');
    const markdown = '# Guide\n\nIntroductory text that explains what a reader can do with this page.\n\n<script>alert("unsafe")</script>\n\n![Dashboard](screenshots/01-dashboard.png)\n\n| Name | Meaning |\n| --- | --- |\n| — | Unknown |\n\n## Repeated\n\n## Repeated\n';
    const page = describePage('docs/22-usage.md', markdown);
    const assets = new Map();
    const html = renderMarkdown(page, new Map([[page.source, page]]), assets, root, 'https://example.com/repo');
    const dom = new JSDOM(html);
    const document = dom.window.document;
    assert.equal(document.querySelector('script'), null);
    assert.equal(document.querySelector('p figure'), null);
    assert.ok(document.querySelector('figure a[data-lightbox] img[alt="Dashboard"]'));
    assert.equal(document.querySelectorAll('.annotation[aria-hidden="true"]').length, 3);
    assert.match(document.querySelector('figcaption').textContent, /2026-11-30/);
    assert.equal(document.querySelector('tbody td:last-child').textContent, 'Unknown');
    assert.ok(document.getElementById('repeated-1'));
    assert.equal(assets.get('media/docs/screenshots/01-dashboard.png'), 'docs/screenshots/01-dashboard.png');
    dom.window.close();
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('HTML validation rejects broken media, missing headings, and duplicate IDs', async () => {
  const output = mkdtempSync(join(tmpdir(), 'yoke-docs-links-'));
  try {
    writeFileSync(join(output, 'index.html'), '<!doctype html><html><body><h1 id="intro">Intro</h1><p id="intro">Duplicate</p><a href="other.html#missing">Broken</a><img src="missing.svg"></body></html>');
    writeFileSync(join(output, 'other.html'), '<!doctype html><html><body><h1 id="other">Other</h1></body></html>');
    const result = await validateDocumentation({ output, pages: [{ route: 'index.html' }, { route: 'other.html' }] });
    assert.ok(result.failures.some((failure) => failure.includes('duplicate id intro')));
    assert.ok(result.failures.some((failure) => failure.includes('missing heading')));
    assert.ok(result.failures.some((failure) => failure.includes('missing local target missing.svg')));
  } finally { rmSync(output, { recursive: true, force: true }); }
});
