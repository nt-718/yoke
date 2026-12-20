// Progressive enhancement: all documentation and links work without JavaScript.
(() => {
  const config = JSON.parse(document.body.dataset.docs);
  const search = document.querySelector('.search-dialog');
  const input = document.getElementById('docs-search');
  const results = search.querySelector('.search-results');
  const status = search.querySelector('.search-status');
  const imageDialog = document.querySelector('.image-dialog');
  const imageZoom = imageDialog.querySelector('[data-image-zoom]');
  const toggleZoom = () => {
    const zoomed = imageDialog.classList.toggle('is-zoomed');
    imageZoom.textContent = zoomed ? config.zoomFit : config.zoomActual;
    imageZoom.setAttribute('aria-pressed', String(zoomed));
  };
  let indexPromise;
  let request = 0;
  const normalize = (text) => text.normalize('NFKC').toLocaleLowerCase();

  const loadIndex = () => {
    if (window.yokeDocsIndex) return Promise.resolve(window.yokeDocsIndex);
    if (!indexPromise) {
      indexPromise = new Promise((resolve, reject) => {
        const script = document.createElement('script');
        script.src = config.source;
        script.onload = () => resolve(window.yokeDocsIndex);
        script.onerror = () => { script.remove(); indexPromise = null; reject(new Error('Search index unavailable')); };
        document.head.append(script);
      });
    }
    return indexPromise;
  };
  const renderResults = async () => {
    const current = ++request;
    const query = normalize(input.value.trim());
    results.replaceChildren();
    if (!query) { status.textContent = config.searchStart; return; }
    status.textContent = config.searchLoading;
    try {
      const index = await loadIndex();
      if (current !== request || !search.open) return;
      const terms = query.split(/\s+/);
      const matches = index.map((entry) => {
        const title = normalize(entry.title);
        const headings = normalize(entry.headings);
        const text = normalize(entry.text);
        if (!terms.every((term) => text.includes(term) || title.includes(term))) return null;
        const priority = { usage: 24, architecture: 20, home: 12 }[entry.kind] ?? (entry.route.includes('/adr/') ? -12 : 0);
        const score = terms.reduce((sum, term) => sum + (title.includes(term) ? 30 : headings.includes(term) ? 8 : 1), priority + (entry.lang === config.lang ? 4 : 0));
        return { entry, score };
      }).filter(Boolean).sort((a, b) => b.score - a.score || a.entry.route.localeCompare(b.entry.route));
      status.textContent = matches.length ? matches.length + ' ' + config.results : config.searchEmpty;
      for (const { entry } of matches.slice(0, 12)) {
        const item = document.createElement('li');
        const link = document.createElement('a');
        link.href = config.base + entry.route;
        const title = document.createElement('strong');
        title.textContent = entry.title;
        const lang = document.createElement('small');
        lang.textContent = entry.lang === 'ja' ? 'JA' : 'EN';
        title.append(lang);
        const excerpt = document.createElement('p');
        const normalized = normalize(entry.text);
        const first = terms.map((term) => normalized.indexOf(term)).find((position) => position >= 0) ?? 0;
        const start = Math.max(0, first - 35);
        excerpt.textContent = (start ? '…' : '') + entry.text.slice(start, start + 150).replace(/\n/g, ' ') + '…';
        link.append(title, excerpt);
        item.append(link);
        results.append(item);
      }
    } catch { if (current === request) status.textContent = config.searchError; }
  };
  const openSearch = () => {
    if (imageDialog.open) imageDialog.close();
    if (!search.open) search.showModal();
    input.focus();
    input.select();
    renderResults();
  };
  document.querySelectorAll('[data-search-open]').forEach((button) => button.addEventListener('click', openSearch));
  input.addEventListener('input', renderResults);
  search.addEventListener('keydown', (event) => {
    const links = [...results.querySelectorAll('a')];
    const index = links.indexOf(document.activeElement);
    if (event.key === 'ArrowDown' && links.length) {
      event.preventDefault();
      links[Math.min(index + 1, links.length - 1)].focus();
    } else if (event.key === 'ArrowUp' && index >= 0) {
      event.preventDefault();
      if (index === 0) input.focus(); else links[index - 1].focus();
    } else if (event.key === 'Enter' && document.activeElement === input && links.length) {
      event.preventDefault(); links[0].click();
    }
  });
  document.addEventListener('keydown', (event) => {
    const editing = event.target.closest('input, textarea, [contenteditable="true"]');
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k' || event.key === '/' && !editing) {
      event.preventDefault(); openSearch();
    }
  });
  document.querySelectorAll('[data-dialog-close]').forEach((button) => button.addEventListener('click', () => button.closest('dialog').close()));
  document.querySelectorAll('dialog').forEach((dialog) => dialog.addEventListener('click', (event) => {
    if (event.target === dialog) {
      const bounds = dialog.getBoundingClientRect();
      if (event.clientX < bounds.left || event.clientX > bounds.right || event.clientY < bounds.top || event.clientY > bounds.bottom) dialog.close();
    }
  }));

  document.querySelectorAll('[data-lightbox]').forEach((link) => link.addEventListener('click', (event) => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    const source = link.querySelector('img');
    const target = imageDialog.querySelector('img');
    target.src = source.src;
    target.alt = source.alt;
    imageDialog.querySelector('.image-description').textContent = source.alt + (config.lang === 'ja' ? ' · 画像をクリックで原寸表示' : ' · Click the image for its original size');
    imageDialog.classList.remove('is-zoomed');
    imageZoom.textContent = config.zoomActual;
    imageZoom.setAttribute('aria-pressed', 'false');
    imageDialog.showModal();
  }));
  imageDialog.querySelector('img').addEventListener('click', toggleZoom);
  imageZoom.addEventListener('click', toggleZoom);

  document.querySelectorAll('.prose pre').forEach((block) => {
    const code = block.querySelector('code');
    if (!code) return;
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'copy-button';
    button.textContent = config.copy;
    button.addEventListener('click', async () => {
      try { await navigator.clipboard.writeText(code.textContent); button.textContent = config.copied; }
      catch {
        const selection = window.getSelection();
        const range = document.createRange();
        range.selectNodeContents(code);
        selection.removeAllRanges();
        selection.addRange(range);
        button.textContent = config.copyError;
      }
      setTimeout(() => { button.textContent = config.copy; }, 2000);
    });
    block.append(button);
  });

  // Filter long reference tables while preserving the original links and rows.
  document.querySelectorAll('.prose .table-scroll').forEach((scroll) => {
    const rows = [...scroll.querySelectorAll('tbody tr')];
    if (rows.length < 12) return;
    const toolbar = document.createElement('div');
    toolbar.className = 'table-filter';
    const label = document.createElement('label');
    label.textContent = config.filterTable;
    const field = document.createElement('input');
    field.type = 'search';
    field.placeholder = config.filterPlaceholder;
    label.append(field);
    const count = document.createElement('span');
    count.setAttribute('aria-live', 'polite');
    const texts = rows.map((row) => normalize(row.textContent));
    const apply = () => {
      const terms = normalize(field.value.trim()).split(/\s+/).filter(Boolean);
      let matches = 0;
      rows.forEach((row, index) => {
        row.hidden = !terms.every((term) => texts[index].includes(term));
        if (!row.hidden) matches++;
      });
      count.textContent = matches + ' / ' + rows.length + ' ' + config.matchingRows;
    };
    field.addEventListener('input', apply);
    toolbar.append(label, count);
    scroll.before(toolbar);
    apply();
  });

  const library = document.querySelector('[data-document-library]');
  if (library) {
    const query = library.querySelector('[data-catalog-query]');
    const category = library.querySelector('[data-catalog-category]');
    const state = library.querySelector('[data-catalog-state]');
    const more = library.querySelector('[data-catalog-more]');
    const cards = [...library.querySelectorAll('.document-card')];
    const texts = cards.map((card) => normalize(card.dataset.search));
    const parameters = new URLSearchParams(location.search);
    for (const [key, field] of [['category', category], ['state', state]]) {
      const initial = parameters.get(key);
      if ([...field.options].some((option) => option.value === initial)) field.value = initial;
    }
    query.value = parameters.get('q') ?? '';
    let limit = 24;
    const apply = (reset) => {
      if (reset) limit = 24;
      const terms = normalize(query.value.trim()).split(/\s+/).filter(Boolean);
      let total = 0;
      cards.forEach((card, index) => {
        const match = (!category.value || card.dataset.category === category.value) &&
          (!state.value || card.dataset.state === state.value) && terms.every((term) => texts[index].includes(term));
        card.hidden = !match || total >= limit;
        if (match) total++;
      });
      library.querySelector('.catalog-count').textContent = total + (config.lang === 'ja' ? '件の資料' : ' documents');
      library.querySelector('.catalog-empty').hidden = total !== 0;
      more.hidden = total <= limit;
    };
    query.addEventListener('input', () => apply(true));
    category.addEventListener('change', () => apply(true));
    state.addEventListener('change', () => apply(true));
    more.addEventListener('click', () => { limit += 24; apply(false); });
    apply(true);
  }

  if ('IntersectionObserver' in window) {
    const links = [...document.querySelectorAll('.toc-link')];
    const observer = new IntersectionObserver((entries) => {
      const visible = entries.filter((entry) => entry.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top);
      if (!visible.length) return;
      for (const link of links) link.classList.toggle('active', decodeURIComponent(link.hash.slice(1)) === visible[0].target.id);
    }, { rootMargin: '-12% 0px -72% 0px' });
    document.querySelectorAll('.prose h2[id], .prose h3[id]').forEach((heading) => observer.observe(heading));
  }
})();
