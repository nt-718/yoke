import { createElement as h } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { DECISION_ID, parseDecision } from './decisions.mjs';

export const documentCategories = {
  guides: ['使い方・入口', 'Guides'], specifications: ['仕様・仕組み', 'Specifications'],
  components: ['画面設計', 'Components'], development: ['開発・検証', 'Development'],
  plans: ['計画・改善', 'Plans and improvements'], generated: ['生成リファレンス', 'Generated references'],
  decisions: ['判断記録', 'Decisions'], archives: ['過去の記録', 'Archives'],
};
export const documentStates = {
  current: ['参照資料', 'Reference'], planned: ['計画', 'Planned'], paused: ['保留', 'Paused'],
  partial: ['一部実装', 'Partly implemented'], generated: ['自動生成', 'Generated'],
  historical: ['日付付きの記録', 'Historical record'], accepted: ['採用済み（記録時）', 'Accepted at the time'],
  proposed: ['提案', 'Proposed'], rejected: ['不採用', 'Rejected'], deprecated: ['非推奨', 'Deprecated'],
  superseded: ['置き換え済み', 'Superseded'],
};
export const localized = (pair, lang) => pair[lang === 'en' ? 1 : 0];

function category(source) {
  if (new RegExp(`^docs/adr/${DECISION_ID}\\.md$`).test(source)) return 'decisions';
  if (source.startsWith('docs/reports/')) return 'archives';
  if (source.startsWith('docs/components/')) return 'components';
  if (source.startsWith('docs/generated/')) return 'generated';
  if (/^docs\/(?:17-|18-|19-|23-|24-)/.test(source)) return 'plans';
  if (/^docs\/(?:INDEX|guide-map|22-usage|20-glossary)/.test(source) || /^README/.test(source) || source.startsWith('docs/screenshots/')) return 'guides';
  if (/^docs\/(?:00-|01-|02-|03-|04-|05-|06-|07-|08-|09-|14-|15-cli-|16-)/.test(source)) return 'specifications';
  return 'development';
}
const textOf = (node) => node.value ?? node.alt ?? (node.children ?? []).map(textOf).join('');

export function readingMetadata(source, markdown, ast, headings) {
  let state = source.startsWith('docs/generated/') ? 'generated' : category(source) === 'archives' ? 'historical' : 'current';
  let notice = null;
  if (source === 'docs/17-v2-extension-plan.md') {
    state = 'paused';
    notice = ['保留中の構想です。ここにある案を現行機能や提供時期の約束として扱わないでください。', 'These paused proposals are not current features or release commitments.'];
  } else if (source === 'docs/23-ai-dlc-adoption-plan.md') {
    state = 'planned';
    notice = ['採用計画です。既存のプレイブック機能と、今後の工程ごとの提案・制御を分けて読みます。', 'Existing playbooks are separate from proposed stage-level control.'];
  } else if (source === 'docs/24-lean-verification-plan.md') {
    state = 'partial';
    notice = ['活動状態・承認処理のFV-A01〜14を実装済みです。ほかの候補や変換方式は計画として区別します。', 'FV-A01–14 cover activity and approvals. Other candidates and translations remain plans.'];
  } else if (category(source) === 'archives') {
    notice = ['日付付きの記録です。当時の未確認や指摘は、後続の記録と現行仕様を合わせて確認してください。', 'Read historical findings alongside later evidence and current specifications.'];
  }
  let decision = null;
  const id = source.match(new RegExp(`/(${DECISION_ID})\\.md$`))?.[1];
  if (id) {
    const parsed = parseDecision(id, markdown);
    if (parsed.errors.length) throw new Error(parsed.errors.join('\n'));
    state = parsed.meta.status.startsWith('superseded') ? 'superseded' : parsed.meta.status;
    const supersededBy = parsed.meta.status.match(/^superseded by (DEC-\S+)$/)?.[1];
    const steps = [];
    for (const names of [['Context and Problem Statement'], ['Decision Outcome'], ['Consequences', 'Confirmation', 'Unverified Points and Constraints']]) {
      const heading = headings.find((candidate) => names.includes(candidate.text));
      if (!heading) continue;
      const index = ast.children.findIndex((node) => node.type === 'heading' && textOf(node) === heading.text);
      let end = index + 1;
      while (end < ast.children.length && !(ast.children[end].type === 'heading' && ast.children[end].depth <= heading.depth)) end++;
      const body = ast.children.slice(index + 1, end).find((node) => ['paragraph', 'list'].includes(node.type));
      steps.push({ heading, excerpt: body ? textOf(body).slice(0, 220) : '' });
    }
    decision = { id, date: parsed.meta.date, before: parsed.meta.amends ?? [], after: [...new Set([...(parsed.meta['amended-by'] ?? []), ...(supersededBy ? [supersededBy] : [])])], related: parsed.meta.related ?? [], steps };
  }
  return { category: category(source), state, notice, decision };
}

export function DecisionGuide({ page, doc }) {
  const { decision, lang } = page;
  if (!decision) return null;
  const t = (ja, en) => lang === 'en' ? en : ja;
  const refs = (ids) => ids.map((id) => h('a', { key: id, href: doc('docs/adr/' + id + '.md') }, id));
  return h('section', { className: 'decision-guide', 'aria-label': t('判断の背景と変更の関係', 'Decision context and amendments') },
    h('div', { className: 'decision-caption' }, h('time', { dateTime: decision.date }, decision.date),
      h('span', { className: 'state-badge state-' + page.state }, localized(documentStates[page.state], lang)),
      h('span', null, t('当時の記録・後続の変更も確認', 'Dated record; check later changes'))),
    decision.before.length || decision.after.length ? h('div', { className: 'decision-lineage', 'aria-label': t('変更する判断と後続の判断', 'Earlier and later decisions') },
      h('div', null, h('small', null, t('変更する判断', 'Amends')), decision.before.length ? refs(decision.before) : h('span', null, '—')),
      h('span', { className: 'lineage-arrow', 'aria-hidden': true }, '→'), h('strong', { className: 'lineage-current' }, decision.id),
      h('span', { className: 'lineage-arrow', 'aria-hidden': true }, '→'),
      h('div', null, h('small', null, t('後続の変更・置き換え', 'Later amendments')), decision.after.length ? refs(decision.after) : h('span', null, '—'))) : null,
    h('div', { className: 'decision-steps' }, ...decision.steps.map((step, index) => h('a', { key: step.heading.id, href: '#' + step.heading.id },
      h('small', null, '0' + (index + 1) + ' / ' + [t('背景', 'Context'), t('決定', 'Decision'), t('影響・確認', 'Consequences')][index]),
      h('p', null, step.excerpt || step.heading.text)))),
    decision.related.length ? h('div', { className: 'decision-related' }, h('small', null, t('関連（置き換えとは別）', 'Related, not necessarily replaced')), ...refs(decision.related)) : null);
}

export function RegionMap({ page }) {
  if (page.category !== 'components') return null;
  const regions = page.headings.filter((heading) => heading.depth === 3);
  if (!regions.length) return null;
  const en = page.lang === 'en';
  return h('details', { className: 'region-map', open: regions.length <= 8 },
    h('summary', null, en ? 'Explore the regions on this screen' : 'この画面の領域をたどる', h('span', null, regions.length)),
    h('div', { className: 'region-root' }, page.title.replaceAll(String.fromCharCode(96), '')),
    h('ol', { className: 'region-grid' }, ...regions.map((heading, index) => h('li', { key: heading.id },
      h('a', { href: '#' + heading.id }, h('small', null, String(index + 1).padStart(2, '0')), heading.text)))),
    h('p', { className: 'map-note' }, en ? 'Select a region for its element IDs, states, and code.' : '設計書の順に並んでいます。領域を選ぶと要素ID・状態・コードの表へ移動します。'));
}

export function libraryHtml(page, pages, doc) {
  if (page.kind !== 'catalog') return '';
  const t = (ja, en) => page.lang === 'en' ? en : ja;
  const categories = Object.keys(documentCategories);
  const items = [...pages.values()].filter((candidate) => candidate.kind !== 'catalog').sort((a, b) =>
    categories.indexOf(a.category) - categories.indexOf(b.category) || (a.lang === page.lang ? 0 : 1) - (b.lang === page.lang ? 0 : 1) || a.source.localeCompare(b.source, 'en', { numeric: true }));
  const states = [...new Set(items.map((candidate) => candidate.state))];
  return renderToStaticMarkup(h('section', { className: 'document-library', 'data-document-library': '', 'aria-label': t('すべての資料の一覧', 'All documents') },
    h('div', { className: 'catalog-filters' },
      h('label', null, t('キーワード', 'Keyword'), h('input', { type: 'search', 'data-catalog-query': '', placeholder: t('タイトル・説明・ファイル名', 'Title, description, or filename') })),
      h('label', null, t('分類', 'Category'), h('select', { 'data-catalog-category': '', defaultValue: '' }, h('option', { value: '' }, t('すべて', 'All')), ...categories.map((key) => h('option', { key, value: key }, localized(documentCategories[key], page.lang))))),
      h('label', null, t('状態', 'Status'), h('select', { 'data-catalog-state': '', defaultValue: '' }, h('option', { value: '' }, t('すべて', 'All')), ...states.map((key) => h('option', { key, value: key }, localized(documentStates[key], page.lang)))))),
    h('p', { className: 'catalog-count', 'aria-live': 'polite' }, items.length + t('件の資料', ' documents')),
    h('div', { className: 'document-grid' }, ...items.map((candidate) => h('article', {
      className: 'document-card', key: candidate.source, 'data-category': candidate.category, 'data-state': candidate.state,
      'data-search': candidate.title + ' ' + candidate.description + ' ' + candidate.source + ' ' + localized(documentStates[candidate.state], page.lang),
    }, h('div', { className: 'card-meta' }, h('span', null, localized(documentCategories[candidate.category], page.lang)), h('span', null, candidate.lang.toUpperCase())),
    h('h3', null, h('a', { href: doc(candidate.source) }, candidate.title)), h('p', null, candidate.description),
    h('div', { className: 'card-bottom' }, h('span', { className: 'state-badge state-' + candidate.state }, localized(documentStates[candidate.state], page.lang)), candidate.decision ? h('time', { dateTime: candidate.decision.date }, candidate.decision.date) : null)))),
    h('p', { className: 'catalog-empty', hidden: true }, t('該当する資料はありません。条件を変えてください。', 'No documents match. Try different filters.')),
    h('button', { type: 'button', className: 'catalog-more', 'data-catalog-more': '', hidden: true }, t('さらに表示', 'Show more'))));
}
