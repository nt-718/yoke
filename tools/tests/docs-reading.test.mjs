import test from 'node:test';
import assert from 'node:assert/strict';
import { createElement as h } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { JSDOM } from 'jsdom';
import { readFileSync, mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { describePage } from '../lib/docs-site.mjs';
import { DecisionGuide, RegionMap, libraryHtml } from '../lib/docs-reading.mjs';
import { validateScreenshotManifest } from '../lib/docs-media.mjs';

test('decision reading maps preserve dated status and distinguish amendments from related decisions', () => {
  const source = '---\nstatus: accepted\ndate: 2026-12-20\namends: [DEC-20261220-before]\namended-by: [DEC-20261220-after]\nrelated: [DEC-20261220-related]\n---\n\n# DEC-20261220-this：例\n\n## Context and Problem Statement\n\n当時の背景。\n\n## Decision Outcome\n\n採用した判断。\n\n### Consequences\n\n影響の説明。\n';
  const page = describePage('docs/adr/DEC-20261220-this.md', source);
  assert.equal(page.state, 'accepted');
  assert.equal(page.decision.date, '2026-12-20');
  assert.deepEqual(page.decision.before, ['DEC-20261220-before']);
  assert.deepEqual(page.decision.after, ['DEC-20261220-after']);
  const dom = new JSDOM(renderToStaticMarkup(h(DecisionGuide, { page, doc: (path) => path })));
  assert.match(dom.window.document.querySelector('.decision-caption').textContent, /記録時/);
  assert.deepEqual([...dom.window.document.querySelectorAll('.decision-lineage a')].map((node) => node.textContent), ['DEC-20261220-before', 'DEC-20261220-after']);
  assert.equal(dom.window.document.querySelector('.decision-related a').textContent, 'DEC-20261220-related');
  assert.equal(dom.window.document.querySelectorAll('.decision-steps a').length, 3);
  assert.match(page.markdown, /当時の背景/);
  dom.window.close();
});

test('a reading excerpt does not borrow content from the next decision section', () => {
  const source = '---\nstatus: accepted\ndate: 2026-12-20\n---\n\n# DEC-20261220-this：例\n\n## Context and Problem Statement\n\n## Decision Outcome\n\n決定だけの内容。\n';
  const page = describePage('docs/adr/DEC-20261220-this.md', source);
  assert.equal(page.decision.steps[0].excerpt, '');
  assert.equal(page.decision.steps[1].excerpt, '決定だけの内容。');
});

test('region maps use the actual heading anchors, including duplicate suffixes', () => {
  const page = describePage('docs/components/04-task.md', '# Task\n\n### Session\n\n### Session\n');
  const dom = new JSDOM(renderToStaticMarkup(h(RegionMap, { page })));
  assert.deepEqual([...dom.window.document.querySelectorAll('a')].map((link) => link.getAttribute('href')), ['#session', '#session-1']);
  dom.window.close();
  assert.equal(describePage('docs/17-v2-extension-plan.md', '# Plan\n').state, 'paused');
  assert.equal(describePage('docs/24-lean-verification-plan.md', '# Plan\n').state, 'partial');
});

test('catalog filters combine category, status, and normalized text, with progressive pagination', () => {
  const catalog = describePage('docs/guide-map.md', '# Documents\n');
  const pages = new Map();
  for (let index = 0; index < 30; index++) {
    const page = describePage('docs/example-' + index + '.md', '# Example ' + index + '\n\nA document about testing behavior and the result.\n');
    pages.set(page.source, page);
  }
  const plan = describePage('docs/17-v2-extension-plan.md', '# V2 ＣＬＩ\n\n保留中の計画。\n');
  pages.set(plan.source, plan);
  const config = JSON.stringify({ lang: 'ja', filterTable: '表内を絞り込む', filterPlaceholder: 'ID', matchingRows: '件', searchStart: '検索' });
  const shell = '<!doctype html><body data-docs=\'' + config + '\'><dialog class="search-dialog"><input id="docs-search"><p class="search-status"></p><ol class="search-results"></ol></dialog><dialog class="image-dialog"><button data-image-zoom></button><img><p class="image-description"></p></dialog>';
  const table = '<div class="prose"><div class="table-scroll"><table><tbody>' + Array.from({ length: 14 }, (_, i) => '<tr><td>CMD-' + i + '</td></tr>').join('') + '</tbody></table></div></div>';
  const dom = new JSDOM(shell + libraryHtml(catalog, pages, (path) => path) + table, { runScripts: 'outside-only', url: 'http://localhost/documents.html' });
  dom.window.eval(readFileSync(new URL('../../docs/site/client.js', import.meta.url), 'utf8'));
  const document = dom.window.document;
  assert.equal(document.querySelectorAll('.document-card:not([hidden])').length, 24);
  document.querySelector('[data-catalog-more]').click();
  assert.equal(document.querySelectorAll('.document-card:not([hidden])').length, 31);
  const category = document.querySelector('[data-catalog-category]');
  category.value = 'plans';
  category.dispatchEvent(new dom.window.Event('change'));
  assert.equal(document.querySelectorAll('.document-card:not([hidden])').length, 1);
  const query = document.querySelector('[data-catalog-query]');
  query.value = 'cli';
  query.dispatchEvent(new dom.window.Event('input'));
  assert.equal(document.querySelectorAll('.document-card:not([hidden])').length, 1);
  query.value = 'missing';
  query.dispatchEvent(new dom.window.Event('input'));
  assert.equal(document.querySelector('.catalog-empty').hidden, false);
  const field = document.querySelector('.table-filter input');
  field.value = 'CMD-13';
  field.dispatchEvent(new dom.window.Event('input'));
  assert.equal(document.querySelectorAll('tbody tr:not([hidden])').length, 1);
  assert.equal(document.querySelector('tbody tr:not([hidden])').textContent, 'CMD-13');
  dom.window.close();
});

test('capture validation detects stale dimensions and missing screenshot metadata', () => {
  const root = mkdtempSync(join(tmpdir(), 'yoke-docs-media-'));
  try {
    const directory = join(root, 'docs/screenshots');
    mkdirSync(directory, { recursive: true });
    const png = Buffer.alloc(24);
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]).copy(png);
    png.writeUInt32BE(2, 16); png.writeUInt32BE(3, 20);
    writeFileSync(join(directory, 'example.png'), png);
    writeFileSync(join(directory, 'missing.png'), png);
    writeFileSync(join(directory, 'manifest.json'), JSON.stringify({ 'example.png': { date: '2026-12-20', width: 99, height: 3, format: 'image/png', mode: 'demo', title: { ja: '例', en: 'Example' } } }));
    const result = validateScreenshotManifest(root);
    assert.ok(result.failures.some((failure) => failure.includes('dimensions')));
    assert.ok(result.failures.some((failure) => failure.includes('missing.png: missing capture metadata')));
  } finally { rmSync(root, { recursive: true, force: true }); }
});
