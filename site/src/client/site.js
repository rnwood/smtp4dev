/* smtp4dev website interactions: copy buttons, navigation, docs TOC,
   version dialog focus trap, site search and the guides directory filter. */
(() => {
  const body = document.body;
  const base = body.dataset.base || '/';
  const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  /* ── Copy buttons ─────────────────────────────────────────────────── */
  async function copyText(text) {
    try {
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(text);
        return true;
      }
    } catch { /* fall through to legacy path */ }
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.cssText = 'position:fixed;left:-9999px;top:0;opacity:0';
    document.body.appendChild(ta);
    ta.select();
    let ok = false;
    try { ok = document.execCommand('copy'); } catch { ok = false; }
    ta.remove();
    return ok;
  }

  document.addEventListener('click', async (event) => {
    const btn = event.target.closest('[data-copy]');
    if (!btn) return;
    event.preventDefault();
    const ok = await copyText(btn.dataset.copy || '');
    if (!ok) return;
    const label = btn.querySelector('[data-copy-label]');
    if (!btn.dataset.originalLabel && label) btn.dataset.originalLabel = label.textContent;
    btn.classList.add('is-copied');
    if (label) label.textContent = 'Copied';
    clearTimeout(btn._copyTimer);
    btn._copyTimer = setTimeout(() => {
      btn.classList.remove('is-copied');
      if (label && btn.dataset.originalLabel) label.textContent = btn.dataset.originalLabel;
    }, 1600);
  });

  /* ── Mobile site navigation ──────────────────────────────────────── */
  const navToggle = document.querySelector('.nav-toggle');
  const siteHead = document.querySelector('.site-head');
  if (navToggle && siteHead) {
    navToggle.addEventListener('click', () => {
      const open = siteHead.classList.toggle('nav-open');
      navToggle.setAttribute('aria-expanded', String(open));
    });
    siteHead.querySelectorAll('.nav-links a').forEach((a) =>
      a.addEventListener('click', () => {
        siteHead.classList.remove('nav-open');
        navToggle.setAttribute('aria-expanded', 'false');
      })
    );
  }

  const docsMenuBtn = document.querySelector('.docs-menu-btn');
  const docsShell = document.querySelector('.docs-shell');
  if (docsMenuBtn && docsShell) {
    docsMenuBtn.addEventListener('click', () => {
      const open = docsShell.classList.toggle('nav-open');
      docsMenuBtn.setAttribute('aria-expanded', String(open));
    });
  }

  /* ── Docs "missing page" notice after falling back to a version index ─ */
  const missingNotice = document.getElementById('missing-page-notice');
  if (missingNotice) {
    const params = new URLSearchParams(location.search);
    const missing = params.get('missing');
    const version = body.dataset.docsVersion;
    if (missing) {
      const slug = missing === 'index' ? 'That page' : `“${missing.replace(/[-/]/g, ' ')}”`;
      missingNotice.textContent = `${slug} is not part of the v${version} docs, so here is the documentation index for that release instead. Pick a page from the sidebar, or change version above.`;
      missingNotice.hidden = false;
    }
  }

  /* ── Version dialog: preserve #fragment, move focus, trap Tab, Esc ── */
  const dialog = document.getElementById('version-dialog');
  if (dialog && body.classList.contains('modal-open')) {
    const pageContent = document.querySelector('.docs-view');
    if (pageContent) pageContent.inert = true;

    if (location.hash) {
      dialog.querySelectorAll('a[href]').forEach((a) => {
        const href = a.getAttribute('href') || '';
        if (!/^(https?:|mailto:|tel:|#)/i.test(href) && !href.includes('#')) {
          a.setAttribute('href', href + location.hash);
        }
      });
    }

    const card = dialog.querySelector('.modal-card');
    if (card) {
      card.setAttribute('tabindex', '-1');
      card.focus({ preventScroll: true });
    }

    const closeDialog = () => {
      const closer = dialog.querySelector('.modal-x');
      if (closer) location.href = closer.getAttribute('href');
    };

    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        closeDialog();
        return;
      }
      if (event.key !== 'Tab' || !card) return;
      const focusables = [...dialog.querySelectorAll('a[href], button, [tabindex]:not([tabindex="-1"])')]
        .filter((el) => !el.hasAttribute('disabled') && el.offsetParent !== null);
      if (!focusables.length) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const active = document.activeElement;
      if (event.shiftKey) {
        if (active === first || active === card || !dialog.contains(active)) {
          event.preventDefault();
          last.focus();
        }
      } else if (active === last) {
        event.preventDefault();
        first.focus();
      }
    });
  }

  /* ── TOC scroll spy (docs + guides) ──────────────────────────────── */
  const tocLinks = [...document.querySelectorAll('a.toc-link[href^="#"]')];
  if (tocLinks.length) {
    const targets = [...new Set(tocLinks.map((a) => a.getAttribute('href').slice(1)))]
      .map((id) => document.getElementById(id))
      .filter(Boolean);
    let scheduled = false;
    const update = () => {
      scheduled = false;
      if (!targets.length) return;
      let current = targets[0].id;
      for (const target of targets) {
        if (target.getBoundingClientRect().top <= 150) current = target.id;
        else break;
      }
      const atBottom = window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 4;
      if (atBottom) current = targets[targets.length - 1].id;
      tocLinks.forEach((a) => a.classList.toggle('active', a.getAttribute('href') === `#${current}`));
    };
    const onScroll = () => {
      if (scheduled) return;
      scheduled = true;
      requestAnimationFrame(update);
    };
    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('resize', onScroll);
    update();
  }

  /* ── Guides directory filter ─────────────────────────────────────── */
  const filterInput = document.getElementById('guide-filter');
  const guideCards = [...document.querySelectorAll('[data-guide-card]')];
  const guideSections = [...document.querySelectorAll('[data-guide-section]')];
  const filterEmpty = document.getElementById('guide-filter-empty');
  const filterClear = document.getElementById('guide-filter-clear');
  const filterCount = document.getElementById('guide-filter-count');

  function applyGuideFilter() {
    if (!filterInput) return;
    const query = filterInput.value.trim().toLowerCase();
    const tokens = query.split(/\s+/).filter(Boolean);
    let totalVisible = 0;
    for (const card of guideCards) {
      const hay = (card.dataset.search || '').toLowerCase();
      const visible = tokens.every((t) => hay.includes(t));
      card.classList.toggle('is-hidden', !visible);
      if (visible) totalVisible += 1;
    }
    for (const section of guideSections) {
      const cards = [...section.querySelectorAll('[data-guide-card]')];
      const visible = cards.filter((c) => !c.classList.contains('is-hidden')).length;
      section.classList.toggle('is-hidden', visible === 0);
      const count = section.querySelector('[data-category-count]');
      if (count) count.textContent = visible === cards.length ? `${cards.length} guides` : `${visible} of ${cards.length} guides`;
    }
    if (filterEmpty) filterEmpty.hidden = !(tokens.length > 0 && totalVisible === 0);
    if (filterCount) filterCount.textContent = tokens.length ? `${totalVisible} of ${guideCards.length} guides` : `${guideCards.length} guides`;
  }

  if (filterInput && guideCards.length) {
    const initial = new URLSearchParams(location.search).get('q');
    if (initial) filterInput.value = initial;
    filterInput.addEventListener('input', applyGuideFilter);
    if (filterClear) {
      filterClear.addEventListener('click', () => {
        filterInput.value = '';
        applyGuideFilter();
        filterInput.focus();
      });
    }
    document.querySelectorAll('[data-category-jump]').forEach((a) => {
      a.addEventListener('click', () => {
        if (filterInput.value.trim()) {
          filterInput.value = '';
          applyGuideFilter();
        }
      });
    });
    applyGuideFilter();
  }

  /* ── Site search dialog ──────────────────────────────────────────── */
  const searchLayer = document.getElementById('search-dialog');
  const searchInput = document.getElementById('search-input');
  const searchResults = document.getElementById('search-results');
  const searchCount = document.getElementById('search-count');
  let searchIndex = null;
  let searchLoading = null;
  let searchActive = 0;
  let searchHits = [];
  let lastFocused = null;

  function escapeText(s) { return String(s == null ? '' : s); }

  function entryUrl(entry) {
    if (entry.type === 'docs') {
      const docsBase = body.dataset.docsBase;
      const currentVersion = body.dataset.docsVersion;
      const inThisVersion = !entry.versions || !currentVersion || entry.versions.includes(currentVersion);
      if (docsBase && inThisVersion) return docsBase + (entry.slug ? `${entry.slug}/` : '');
      return `${base}docs/${entry.slug ? `${entry.slug}/` : ''}`;
    }
    if (entry.type === 'guide') return `${base}guides/${entry.slug}/`;
    if (entry.type === 'integration') return base + (entry.path || `guides/integration-testing/${entry.slug}/`);
    return base + (entry.path || '');
  }

  function loadSearchIndex() {
    if (searchIndex) return Promise.resolve(searchIndex);
    if (!searchLoading) {
      searchLoading = fetch(body.dataset.searchIndex || `${base}search-index.json`)
        .then((r) => { if (!r.ok) throw new Error(`Search index HTTP ${r.status}`); return r.json(); })
        .then((data) => { searchIndex = Array.isArray(data) ? data : data.entries || []; return searchIndex; });
    }
    return searchLoading;
  }

  function setActiveResult(index) {
    if (!searchHits.length) return;
    searchActive = (index + searchHits.length) % searchHits.length;
    searchResults.querySelectorAll('.search-result').forEach((el, i) => {
      const active = i === searchActive;
      el.classList.toggle('is-active', active);
      el.setAttribute('aria-selected', String(active));
      if (active) el.scrollIntoView({ block: 'nearest' });
    });
  }

  function runSearch() {
    const query = searchInput.value.trim().toLowerCase();
    const tokens = query.split(/\s+/).filter(Boolean);
    searchResults.replaceChildren();
    searchHits = [];
    searchActive = 0;
    if (searchCount) searchCount.textContent = '';
    if (!tokens.length) {
      const empty = document.createElement('div');
      empty.className = 'search-empty';
      empty.textContent = 'Start typing to search the docs and email testing guides.';
      searchResults.appendChild(empty);
      return;
    }
    if (!searchIndex) {
      const empty = document.createElement('div');
      empty.className = 'search-empty';
      empty.textContent = searchLoading ? 'Loading search index…' : 'Search is unavailable right now.';
      searchResults.appendChild(empty);
      return;
    }
    const scored = [];
    for (const entry of searchIndex) {
      const title = (entry.title || '').toLowerCase();
      const extra = `${entry.excerpt || ''} ${entry.keywords || ''} ${entry.category || ''} ${entry.section || ''}`.toLowerCase();
      const hay = `${title} ${extra}`;
      if (!tokens.every((t) => hay.includes(t))) continue;
      let score = entry.type === 'docs' ? 2 : 1;
      for (const t of tokens) {
        if (title.startsWith(t)) score += 8;
        else if (title.includes(t)) score += 5;
        else if (extra.includes(t)) score += 1;
      }
      scored.push({ entry, score });
    }
    scored.sort((a, b) => b.score - a.score || a.entry.title.localeCompare(b.entry.title));
    searchHits = scored.slice(0, 12).map((s) => s.entry);
    if (!searchHits.length) {
      const empty = document.createElement('div');
      empty.className = 'search-empty';
      empty.textContent = `No docs or guides match “${searchInput.value.trim()}”. Try a product name like “Laravel”, “WordPress” or “curl”.`;
      searchResults.appendChild(empty);
      if (searchCount) searchCount.textContent = '0 results';
      return;
    }
    searchHits.forEach((entry, i) => {
      const a = document.createElement('a');
      a.className = `search-result${i === 0 ? ' is-active' : ''}`;
      a.href = entryUrl(entry);
      a.setAttribute('role', 'option');
      a.setAttribute('aria-selected', String(i === 0));
      a.dataset.resultIndex = String(i);
      const kind = document.createElement('span');
      kind.className = 'sr-kind';
      kind.textContent = entry.type === 'docs' ? 'Docs' : entry.type === 'integration' ? 'Testing' : 'Guide';
      const bodyEl = document.createElement('span');
      bodyEl.className = 'sr-body';
      const b = document.createElement('b');
      b.textContent = entry.title;
      const sub = document.createElement('span');
      sub.textContent = entry.type === 'docs'
        ? (entry.section ? `${entry.section} · docs` : 'Documentation')
        : `${entry.category || 'Guide'} · ${entry.excerpt || entry.h1 || ''}`;
      bodyEl.append(b, sub);
      const arrow = document.createElement('span');
      arrow.className = 'sr-arrow';
      arrow.textContent = '→';
      a.append(kind, bodyEl, arrow);
      a.addEventListener('mouseenter', () => setActiveResult(i));
      searchResults.appendChild(a);
    });
    if (searchCount) searchCount.textContent = `${searchHits.length}${scored.length > 12 ? '+' : ''} result${searchHits.length === 1 ? '' : 's'}`;
  }

  function openSearch() {
    if (!searchLayer) return;
    if (body.classList.contains('modal-open')) return;
    lastFocused = document.activeElement;
    searchLayer.hidden = false;
    body.classList.add('search-open');
    searchInput.focus();
    searchInput.select();
    loadSearchIndex().then(runSearch).catch(() => {
      searchLoading = null;
      runSearch();
      const empty = searchResults.querySelector('.search-empty');
      if (empty) empty.textContent = 'Search is unavailable right now.';
    });
  }

  function closeSearch() {
    if (!searchLayer || searchLayer.hidden) return;
    searchLayer.hidden = true;
    body.classList.remove('search-open');
    if (lastFocused && typeof lastFocused.focus === 'function') lastFocused.focus();
  }

  if (searchLayer && searchInput) {
    document.querySelectorAll('[data-search-open]').forEach((btn) =>
      btn.addEventListener('click', (event) => { event.preventDefault(); openSearch(); })
    );
    searchLayer.querySelectorAll('[data-search-close]').forEach((el) =>
      el.addEventListener('click', (event) => { event.preventDefault(); closeSearch(); })
    );
    searchInput.addEventListener('input', runSearch);
    searchInput.addEventListener('keydown', (event) => {
      if (event.key === 'ArrowDown') { event.preventDefault(); setActiveResult(searchActive + 1); }
      else if (event.key === 'ArrowUp') { event.preventDefault(); setActiveResult(searchActive - 1); }
      else if (event.key === 'Enter') {
        event.preventDefault();
        const hit = searchHits[searchActive];
        if (hit) location.href = entryUrl(hit);
      } else if (event.key === 'Escape') {
        event.preventDefault();
        closeSearch();
      }
    });
    document.addEventListener('keydown', (event) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        if (searchLayer.hidden) openSearch(); else closeSearch();
      } else if (event.key === 'Escape' && !searchLayer.hidden) {
        event.preventDefault();
        closeSearch();
      }
    });
  }

  // Smooth same-page anchors for browsers that ignore scroll-behavior.
  document.querySelectorAll('a[href^="#"]').forEach((a) => {
    a.addEventListener('click', (event) => {
      const id = a.getAttribute('href').slice(1);
      if (!id) return;
      const target = document.getElementById(id);
      if (!target) return;
      event.preventDefault();
      target.scrollIntoView({ behavior: reduceMotion ? 'auto' : 'smooth', block: 'start' });
      history.replaceState(null, '', `#${id}`);
    });
  });
})();
