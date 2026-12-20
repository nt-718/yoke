// Content stays in Markdown; this file owns shared navigation and media annotations.
export const primarySources = {
  ja: ['docs/INDEX.md', 'docs/22-usage.md', 'docs/03-architecture.md', 'docs/guide-map.md'],
  en: ['docs/INDEX.en.md', 'docs/22-usage.en.md', 'docs/03-architecture.en.md', 'docs/guide-map.en.md'],
};

export const primaryRoutes = {
  'docs/INDEX.md': 'index.html',
  'docs/22-usage.md': 'usage.html',
  'docs/03-architecture.md': 'architecture.html',
  'docs/INDEX.en.md': 'en/index.html',
  'docs/22-usage.en.md': 'en/usage.html',
  'docs/03-architecture.en.md': 'en/architecture.html',
  'docs/guide-map.md': 'documents.html',
  'docs/guide-map.en.md': 'en/documents.html',
};

export const labels = {
  ja: {
    home: 'はじめに', usage: '使い方', architecture: 'アーキテクチャ', catalog: '資料一覧',
    filterTable: '表内を絞り込む', filterPlaceholder: 'ID・名前・引数など', matchingRows: '件を表示',
    search: '資料を検索', searchHint: 'キーワードを入力', searchStart: 'タイトル・見出し・本文から探せます。',
    searchEmpty: '該当する資料がありません。別の言葉で試してください。', searchError: '検索データを読み込めませんでした。ページを再読み込みしてください。',
    searchLoading: '資料を読み込み中…', results: '件の検索結果', close: '閉じる',
    onPage: 'このページ', menu: 'ドキュメントのメニュー', skip: '本文へ移動',
    expand: '画像を拡大', zoomHint: 'クリックで拡大', zoomActual: '原寸で見る', zoomFit: '全体を表示', source: 'Markdown原稿',
    photo: '参考画面 · 2026-11-30撮影 · 架空のデモデータ',
    reference: '技術リファレンス', overview: '概要', guide: '使い方ガイド', design: '設計を理解する',
    previous: '前のページ', next: '次のページ', copy: 'コピー', copied: 'コピーしました', copyError: '選択してコピーしてください',
    backTop: '先頭へ', englishHome: 'English home', footer: 'Claude Code・Codex CLIのためのMacアプリ',
  },
  en: {
    home: 'Introduction', usage: 'User guide', architecture: 'Architecture', catalog: 'All docs',
    filterTable: 'Filter this table', filterPlaceholder: 'ID, name, or argument', matchingRows: 'matching rows',
    search: 'Search docs', searchHint: 'Type a keyword', searchStart: 'Search titles, headings, and full text.',
    searchEmpty: 'No matching documents. Try a different keyword.', searchError: 'Could not load search data. Reload the page to try again.',
    searchLoading: 'Loading documents…', results: 'results', close: 'Close',
    onPage: 'On this page', menu: 'Documentation menu', skip: 'Skip to content',
    expand: 'Expand image', zoomHint: 'Click to expand', zoomActual: 'Original size', zoomFit: 'Fit image', source: 'Markdown source',
    photo: 'Reference screenshot · 2026-11-30 · Fictional demo data · Japanese UI',
    reference: 'Technical reference', overview: 'Overview', guide: 'User guide', design: 'Understand the design',
    previous: 'Previous', next: 'Next', copy: 'Copy', copied: 'Copied', copyError: 'Select the text to copy',
    backTop: 'Back to top', englishHome: '日本語', footer: 'A Mac app for Claude Code and Codex CLI',
  },
};

// Japanese reference pages are labeled explicitly in the English navigation.
export const navigation = [
  { title: ['はじめる', 'Get started'], items: [
    ['home', 'はじめに', 'Introduction'], ['usage', '使い方', 'User guide'], ['architecture', 'アーキテクチャ', 'Architecture'], ['catalog', 'すべての資料', 'All documents'],
  ] },
  { title: ['仕様を調べる', 'Specifications · JA'], items: [
    ['docs/00-product-and-scope.md', '製品と対象範囲', 'Product and scope'],
    ['docs/01-functional-requirements.md', '機能要件', 'Requirements'],
    ['docs/02-screens-and-flows.md', '画面と操作', 'Screens and flows'],
    ['docs/components/INDEX.md', '画面の部品とコード', 'Components and code'],
  ] },
  { title: ['仕組みを調べる', 'Under the hood · JA'], items: [
    ['docs/04-data-and-events.md', 'データとイベント', 'Data and events'],
    ['docs/05-cli-adapters.md', 'CLIとの連携', 'CLI integration'],
    ['docs/06-usage-and-dashboard.md', '使用量と利用枠', 'Usage and limits'],
    ['docs/09-security-and-operations.md', '保存と権限', 'Storage and permissions'],
  ] },
  { title: ['開発する', 'Development'], items: [
    ['contributing', '開発・検証の手順', 'Contributing'],
    ['docs/13-decisions-and-open-questions.md', '判断記録（ADR）', 'Decision records · JA'],
    ['docs/11-acceptance-and-testing.md', '受け入れ条件', 'Acceptance criteria · JA'],
  ] },
];

export const annotations = {
  '01-dashboard.png': [{ x: 22, y: 14 }, { x: 72, y: 14 }, { x: 22, y: 28 }],
  '03-workspace-session.png': [{ x: 8, y: 38 }, { x: 44, y: 16 }, { x: 86, y: 13 }],
};
