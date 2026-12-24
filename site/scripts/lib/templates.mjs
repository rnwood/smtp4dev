import {
  BASE_PATH,
  GITHUB_URL,
  RELEASES_URL,
  SITE_NAME,
  absUrl,
  escapeHtml,
  formatDate,
  href,
  readingMinutes,
} from './common.mjs';
import {
  unversionedDocsUrl,
  versionChoiceUrl,
  versionedDocsUrl,
} from './docs.mjs';

export const STAR_COUNT = '4,052';

const ICONS = {
  mail: '<rect x="2.5" y="5" width="19" height="14" rx="1.5"/><path d="M3 6.5l9 6.7 9-6.7"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="1.5"/><path d="M15.5 8.5V6a1.5 1.5 0 0 0-1.5-1.5H6A1.5 1.5 0 0 0 4.5 6v8A1.5 1.5 0 0 0 6 15.5h2.5"/>',
  arrow: '<path d="M4 12h15M13 6l6 6-6 6"/>',
  chev: '<path d="M6 9l6 6 6-6"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 7.5v.5"/>',
  star: '<path d="M12 2.8l2.85 5.78 6.38.93-4.62 4.5 1.09 6.36L12 17.36l-5.7 3.01 1.09-6.36-4.62-4.5 6.38-.93L12 2.8Z"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.6-3.6"/>',
  menu: '<path d="M4 7h16M4 12h16M4 17h16"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  external: '<path d="M14 4h6v6M20 4l-9 9M10 6H5.5A1.5 1.5 0 0 0 4 7.5v11A1.5 1.5 0 0 0 5.5 20h11a1.5 1.5 0 0 0 1.5-1.5V14"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  book: '<path d="M4 5.5A2.5 2.5 0 0 1 6.5 3H20v15H6.5A2.5 2.5 0 0 0 4 20.5v-15Z"/><path d="M4 20.5A2.5 2.5 0 0 1 6.5 18H20v3H6.5A2.5 2.5 0 0 1 4 20.5Z"/>',
  shield: '<path d="M12 3l7 3v5.5c0 4.3-2.8 7.8-7 9.5-4.2-1.7-7-5.2-7-9.5V6l7-3Z"/><path d="M9 12l2.2 2.2L15.5 10"/>',
  terminal: '<path d="M5 7l5 5-5 5M12 17h7"/>',
  layers: '<path d="M12 3l9 5-9 5-9-5 9-5Z"/><path d="M3 12l9 5 9-5M3 16l9 5 9-5"/>',
  spark: '<path d="M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9L12 3Z"/><path d="M19 16l.8 2.2L22 19l-2.2.8L19 22l-.8-2.2L16 19l2.2-.8L19 16Z"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7.5V12l3 2"/>',
  pen: '<path d="M4 20l4.2-1 10.9-10.9a2 2 0 0 0 0-2.8l-.4-.4a2 2 0 0 0-2.8 0L5 15.8 4 20Z"/><path d="M13.5 6.5l4 4"/>',
  github: '<path fill="currentColor" stroke="none" d="M12 .8a11.2 11.2 0 0 0-3.54 21.83c.56.1.77-.24.77-.54v-2.1c-3.12.68-3.78-1.32-3.78-1.32-.51-1.3-1.25-1.64-1.25-1.64-1.02-.7.08-.68.08-.68 1.13.08 1.72 1.16 1.72 1.16 1 1.72 2.63 1.22 3.27.94.1-.73.39-1.23.71-1.51-2.49-.28-5.1-1.25-5.1-5.55 0-1.23.44-2.23 1.16-3.02-.12-.28-.5-1.43.11-2.98 0 0 .95-.3 3.1 1.15a10.8 10.8 0 0 1 5.65 0c2.15-1.45 3.1-1.15 3.1-1.15.61 1.55.23 2.7.11 2.98.72.79 1.16 1.79 1.16 3.02 0 4.31-2.62 5.26-5.12 5.54.4.35.76 1.03.76 2.08v3.08c0 .3.2.65.78.54A11.2 11.2 0 0 0 12 .8Z"/>',
};

export function icon(name, size = 16, cls = '') {
  return `<svg class="ico${cls ? ' ' + cls : ''}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><use href="#i-${name}"/></svg>`;
}

export function svgSprite() {
  const symbols = Object.entries(ICONS)
    .map(([name, content]) => `<symbol id="i-${name}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">${content}</symbol>`)
    .join('\n');
  return `<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0" style="position:absolute;overflow:hidden" aria-hidden="true">\n${symbols}\n</svg>`;
}

const FONT_HREF =
  'https://fonts.googleapis.com/css2?family=Fraunces:ital,opsz,wght@0,9..144,500;0,9..144,600;0,9..144,700;1,9..144,500;1,9..144,600&family=Instrument+Sans:ital,wght@0,400;0,500;0,600;0,700;1,400&family=DM+Mono:wght@400;500&display=swap';

export function head({
  title,
  description,
  canonicalPath = '',
  robots = 'index,follow',
  ogType = 'website',
  jsonLd = null,
  ogImage = 'assets/og-image.png',
  bodyClass = '',
  extraBodyAttrs = '',
}) {
  const canonical = absUrl(canonicalPath);
  const image = absUrl(ogImage);
  const ldScripts = (Array.isArray(jsonLd) ? jsonLd : jsonLd ? [jsonLd] : [])
    .map((obj) => `<script type="application/ld+json">${JSON.stringify(obj).replace(/</g, '\\u003c')}</script>`)
    .join('\n');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(title)}</title>
<meta name="description" content="${escapeHtml(description)}">
<meta name="robots" content="${escapeHtml(robots)}">
<link rel="canonical" href="${escapeHtml(canonical)}">
<meta name="theme-color" content="#14213d">
<meta property="og:site_name" content="smtp4dev">
<meta property="og:type" content="${escapeHtml(ogType)}">
<meta property="og:title" content="${escapeHtml(title)}">
<meta property="og:description" content="${escapeHtml(description)}">
<meta property="og:url" content="${escapeHtml(canonical)}">
<meta property="og:image" content="${escapeHtml(image)}">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="${escapeHtml(title)}">
<meta name="twitter:description" content="${escapeHtml(description)}">
<meta name="twitter:image" content="${escapeHtml(image)}">
<link rel="icon" type="image/png" href="${href('assets/brand/favicon.png')}">
<link rel="apple-touch-icon" href="${href('assets/brand/favicon.png')}">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="${FONT_HREF}" rel="stylesheet">
<link rel="stylesheet" href="${href('assets/site.css')}">
<script src="${href('assets/site.js')}" defer></script>
${ldScripts}
</head>
<body class="${escapeHtml(bodyClass)}" data-base="${escapeHtml(BASE_PATH)}" data-search-index="${escapeHtml(href('search-index.json'))}"${extraBodyAttrs ? ' ' + extraBodyAttrs : ''}>
${svgSprite()}`;
}

export function siteHeader({ active = '', latestVersion }) {
  const navItem = (key, label, url, external = false) =>
    `<a href="${url}"${external ? ' target="_blank" rel="noopener noreferrer"' : ''}${active === key ? ' class="active" aria-current="page"' : ''}>${label}${external ? icon('external', 13) : ''}</a>`;
  return `<div class="topline">
  <div class="wrap">
    <span>Vol. ${escapeHtml(latestVersion)} <span class="dot">◆</span> The fake SMTP server for development &amp; testing</span>
    <span><a href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">Open source on GitHub ↗</a></span>
  </div>
</div>
<header class="site-head">
  <div class="wrap">
    <a class="brand-logo" href="${href('')}" aria-label="smtp4dev home"><img src="${href('assets/brand/logo.png')}" width="205" height="76" alt="smtp4dev"></a>
    <button class="nav-toggle" type="button" aria-expanded="false" aria-controls="primary-nav" aria-label="Toggle navigation">${icon('menu', 22)}</button>
    <nav class="nav-links" id="primary-nav" aria-label="Main">
      ${navItem('features', 'Features', `${href('')}#features`)}
      ${navItem('screenshots', 'Screenshots', `${href('')}#screenshots`)}
      ${navItem('guides', 'Guides', href('guides/'))}
      ${navItem('docs', 'Docs', versionedDocsUrl(latestVersion, ''))}
      ${navItem('github', 'GitHub', GITHUB_URL, true)}
    </nav>
    <div class="nav-right">
      <a class="stars" href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer" aria-label="${STAR_COUNT} GitHub stars">★ <b>${STAR_COUNT}</b> stars</a>
      <a class="btn btn-primary head-cta" href="${versionedDocsUrl(latestVersion, '')}">Get started ${icon('arrow', 15)}</a>
    </div>
  </div>
</header>`;
}

export function siteFooter({ latestVersion }) {
  return `<footer class="site-footer">
  <div class="wrap footer-grid">
    <div class="footer-brand">
      <span class="footer-logo-chip"><img src="${href('assets/brand/logo.png')}" width="205" height="76" alt="smtp4dev" loading="lazy"></span>
      <p>The fake SMTP server for development and testing. Catch every message on localhost, inspect it properly, and never spam a real customer again.</p>
    </div>
    <div class="footer-col">
      <h4>Product</h4>
      <a href="${href('')}#features">Features</a>
      <a href="${href('')}#screenshots">Screenshots</a>
      <a href="${href('guides/')}">Email testing guides</a>
      <a href="${versionedDocsUrl(latestVersion, '')}">Documentation</a>
      <a href="${versionedDocsUrl(latestVersion, 'installation')}">Installation</a>
    </div>
    <div class="footer-col">
      <h4>Project</h4>
      <a href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">GitHub repository</a>
      <a href="${RELEASES_URL}" target="_blank" rel="noopener noreferrer">Releases</a>
      <a href="https://hub.docker.com/r/rnwood/smtp4dev" target="_blank" rel="noopener noreferrer">Docker Hub</a>
      <a href="https://www.nuget.org/packages/Rnwood.Smtp4dev" target="_blank" rel="noopener noreferrer">NuGet package</a>
      <a href="${GITHUB_URL}/blob/master/CONTRIBUTING.md" target="_blank" rel="noopener noreferrer">Contributing</a>
    </div>
    <div class="footer-col footer-note">
      <h4>Release</h4>
      <span class="footer-version">v${escapeHtml(latestVersion)} <em>Latest</em></span>
      <p>Open source under BSD-3-Clause.<br>Built by smtp4dev contributors since 2009.</p>
    </div>
  </div>
  <div class="wrap footer-bottom">
    <span>© smtp4dev contributors · The fake SMTP server for development &amp; testing.</span>
    <span><a href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">Edit this site on GitHub ↗</a></span>
  </div>
</footer>`;
}

/** Version picker shown over unversioned docs URLs (and rendered statically so it works without JS). */
export function versionModal({ targetSlug, targetTitle, docs }) {
  const latest = docs.latest;
  const label = targetSlug === '' ? 'Documentation home' : targetTitle;
  const rows = docs.versions
    .map((v) => {
      const hasPage = v.pages.has(targetSlug);
      const url = versionChoiceUrl(v.tag, v, targetSlug);
      const meta = `${formatDate(v.date)}${hasPage ? '' : ' · opens docs index'}`;
      const tag = v.isLatest ? 'Latest' : 'Stable';
      return `<a class="version-option${v.isLatest ? ' latest' : ''}${hasPage ? '' : ' fallback'}" href="${url}"${v.isLatest ? ' aria-current="true"' : ''} title="${hasPage ? `Open ${label} in v${escapeHtml(v.tag)}` : `This page is not in v${escapeHtml(v.tag)}; opens the docs index`}">
        <span class="vname">v${escapeHtml(v.tag)}</span>
        <span class="vmeta">${escapeHtml(meta)}</span>
        <span class="vtag">${tag}</span>
        <span class="varrow" aria-hidden="true">→</span>
      </a>`;
    })
    .join('\n        ');
  const latestHasPage = latest.pages.has(targetSlug);
  const latestUrl = latestHasPage
    ? versionedDocsUrl(latest.tag, targetSlug)
    : `${versionedDocsUrl(latest.tag, '')}?missing=${encodeURIComponent(targetSlug || 'index')}`;
  const closeUrl = latestUrl;
  return `<div class="modal-layer" id="version-dialog" role="dialog" aria-modal="true" aria-labelledby="version-title" aria-describedby="version-desc" data-modal>
  <a class="modal-scrim" href="${closeUrl}" data-modal-close tabindex="-1" aria-hidden="true"></a>
  <div class="modal-card" role="document">
    <div class="modal-top"><span><b>smtp4dev</b> / Documentation</span><span>Version desk · ${docs.versions.length} releases</span></div>
    <a class="modal-x" href="${closeUrl}" data-modal-close aria-label="Close and open the latest version">×</a>
    <div class="modal-inner">
      <div class="modal-seal" aria-hidden="true">${icon('mail', 38)}<span>Postage ${escapeHtml(latest.tag)}</span></div>
      <div class="modal-body">
        <div class="modal-eyebrow">Unversioned link</div>
        <h2 id="version-title">Choose your <em>edition</em> of the docs.</h2>
        <p class="modal-copy" id="version-desc">You followed a link to <strong>${escapeHtml(label)}</strong> that didn't say which release it was written for. Pick the version you're running and we'll take you to the right page.</p>
      </div>
      <div class="versions" role="list" aria-label="Documentation versions">
        ${rows}
      </div>
      <div class="modal-foot">
        <div class="modal-note"><b>Not sure?</b> Pick the latest release — you can switch again from the docs header. Need v3.9 or earlier? <a href="${RELEASES_URL}" target="_blank" rel="noopener noreferrer">Browse old releases ↗</a></div>
        <a class="btn btn-primary" href="${latestUrl}" data-modal-primary>Continue to latest docs ${icon('arrow', 15)}</a>
      </div>
    </div>
  </div>
</div>`;
}

export function renderSearchDialog() {
  return `<div class="search-layer" id="search-dialog" hidden>
  <a class="search-scrim" href="#" data-search-close tabindex="-1" aria-hidden="true"></a>
  <div class="search-panel" role="dialog" aria-modal="true" aria-label="Search smtp4dev">
    <div class="search-bar">
      ${icon('search', 19)}
      <input type="search" id="search-input" placeholder="Search docs and guides…" autocomplete="off" spellcheck="false" aria-label="Search docs and guides">
      <button type="button" class="search-esc" data-search-close>esc</button>
    </div>
    <div class="search-results" id="search-results" role="listbox" aria-label="Search results">
      <div class="search-empty">Start typing to search the docs and email testing guides.</div>
    </div>
    <div class="search-foot"><span><kbd>↑</kbd><kbd>↓</kbd> browse</span><span><kbd>↵</kbd> open</span><span><kbd>esc</kbd> close</span><span class="search-count" id="search-count"></span></div>
  </div>
</div>`;
}

export function organisationLd() {
  return {
    '@context': 'https://schema.org',
    '@type': 'Organization',
    name: 'smtp4dev',
    url: absUrl(''),
    logo: absUrl('assets/brand/logo.png'),
    sameAs: [GITHUB_URL, 'https://hub.docker.com/r/rnwood/smtp4dev', 'https://www.nuget.org/packages/Rnwood.Smtp4dev'],
  };
}

export function websiteLd(latestVersion) {
  return {
    '@context': 'https://schema.org',
    '@type': 'WebSite',
    name: 'smtp4dev',
    url: absUrl(''),
    description: 'smtp4dev is the fake SMTP server for development and testing. Catch, inspect and test emails on localhost.',
    inLanguage: 'en',
    softwareVersion: latestVersion,
    potentialAction: {
      '@type': 'SearchAction',
      target: `${absUrl('guides/')}?q={search_term_string}`,
      'query-input': 'required name=search_term_string',
    },
  };
}

export function softwareApplicationLd(latestVersion) {
  return {
    '@context': 'https://schema.org',
    '@type': 'SoftwareApplication',
    name: 'smtp4dev',
    applicationCategory: 'DeveloperApplication',
    operatingSystem: 'Windows, Linux, macOS, Docker',
    softwareVersion: latestVersion,
    description:
      'A fake SMTP server for development and testing with a web UI, terminal UI, IMAP and POP3 access, REST API, HTML compatibility reports and TLS support.',
    url: absUrl(''),
    downloadUrl: RELEASES_URL,
    license: 'https://opensource.org/license/bsd-3-clause',
    offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
    author: { '@type': 'Organization', name: 'smtp4dev contributors' },
  };
}

export function breadcrumbLd(items) {
  return {
    '@context': 'https://schema.org',
    '@type': 'BreadcrumbList',
    itemListElement: items.map((item, i) => ({
      '@type': 'ListItem',
      position: i + 1,
      name: item.name,
      item: absUrl(item.path),
    })),
  };
}

export function docsSidebar({ docs, versionInfo, activeSlug, resolver = false }) {
  const groups = versionInfo.nav
    .map((group) => {
      const links = group.items
        .map((item) => {
          const active = item.slug === activeSlug;
          const url = resolver ? versionedDocsUrl(versionInfo.tag, item.slug) : versionedDocsUrl(versionInfo.tag, item.slug);
          return `<a class="side-link${active ? ' active' : ''}" href="${url}"${active ? ' aria-current="page"' : ''}>${escapeHtml(item.label)}</a>`;
        })
        .join('\n        ');
      return `<div class="side-group">
        <div class="side-label">${escapeHtml(group.title)}</div>
        ${links}
      </div>`;
    })
    .join('\n      ');
  return `<aside class="docs-side" id="docs-sidebar" aria-label="Documentation navigation">
      ${groups}
      <div class="side-card">
        <b>Reading an old link?</b>
        <p>Every release keeps its own snapshot of these docs.</p>
        <a href="${unversionedDocsUrl(activeSlug)}">Choose a version ${icon('arrow', 12)}</a>
      </div>
    </aside>`;
}

export function docsHeader({ versionInfo, activeSlug, resolver = false }) {
  const latest = versionInfo;
  const label = resolver ? 'Select version' : `v${versionInfo.tag}`;
  return `<header class="docs-head">
  <div class="wrap">
    <a class="brand-logo" href="${href('')}" aria-label="smtp4dev home"><img src="${href('assets/brand/logo.png')}" width="205" height="76" alt="smtp4dev"></a>
    <span class="head-rule" aria-hidden="true"></span>
    <a class="docs-title" href="${versionedDocsUrl(versionInfo.tag, '')}">Documentation</a>
    <button class="docs-menu-btn" type="button" aria-label="Open documentation navigation" aria-controls="docs-sidebar" aria-expanded="false">${icon('menu', 18)}</button>
    <button class="docs-search" type="button" data-search-open aria-label="Search docs and guides">${icon('search', 15)}<span>Search docs &amp; guides…</span><kbd>⌘ K</kbd></button>
    <a class="version-pill${resolver ? ' resolver' : ''}" href="${unversionedDocsUrl(activeSlug)}" aria-label="Change documentation version"${resolver ? ' aria-haspopup="dialog"' : ''}><span>${escapeHtml(label)}</span>${icon('chev', 12)}</a>
    <a class="gh-link" href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">GitHub ↗</a>
  </div>
</header>`;
}

function renderDocArticle({ docs, versionInfo, page, resolver, activeSlug }) {
  const latest = docs.latest;
  const version = versionInfo.tag;
  const docsHome = versionedDocsUrl(version, '');
  const editUrl = page.relPath
    ? `${GITHUB_URL}/blob/${version}/docs/${page.relPath}`
    : `${GITHUB_URL}/tree/${version}/docs`;
  const tocHtml = page.toc.length
    ? page.toc
        .map(
          (h) =>
            `<a class="toc-link level-${h.level}" href="#${escapeHtml(h.id)}">${escapeHtml(h.text)}</a>`
        )
        .join('\n        ')
    : '<span class="toc-empty">No sections on this page.</span>';
  const prev = page.prev
    ? `<a class="doc-prev" href="${resolver ? unversionedDocsUrl(activeSlug) : versionedDocsUrl(version, page.prev.slug)}"><span>← Previous</span><b>${escapeHtml(page.prev.label)}</b></a>`
    : `<a class="doc-prev" href="${href('')}"><span>← Back to</span><b>smtp4dev home</b></a>`;
  const next = page.next
    ? `<a class="doc-next" href="${resolver ? unversionedDocsUrl(activeSlug) : versionedDocsUrl(version, page.next.slug)}"><span>Next →</span><b>${escapeHtml(page.next.label)}</b></a>`
    : `<a class="doc-next" href="${href('guides/')}"><span>Explore →</span><b>Email testing guides</b></a>`;
  const kicker =
    page.slug === ''
      ? 'Documentation home'
      : `${page.group || 'Documentation'}${typeof page.navIndex === 'number' ? ` · ${String(page.navIndex + 1).padStart(2, '0')}` : ''}`;
  const crumbs = page.slug === ''
    ? `<a href="${href('')}">Home</a><span>/</span><span>Docs</span><span>/</span><span>${resolver ? 'Choose a version' : `v${escapeHtml(version)}`}</span>`
    : `<a href="${href('')}">Home</a><span>/</span><a href="${docsHome}">Docs</a><span>/</span><span>${resolver ? 'Choose a version' : `v${escapeHtml(version)}`}</span><span>/</span><span>${escapeHtml(page.group || page.title)}</span>`;
  return `<article class="docs-main">
      <nav class="crumbs" aria-label="Breadcrumb">${crumbs}</nav>
      <div class="doc-kicker">${escapeHtml(kicker)}</div>
      <h1>${escapeHtml(page.title)}</h1>
      <div class="doc-meta"><span>v${escapeHtml(version)}</span><span>${versionInfo.isLatest ? 'Latest' : 'Archived docs'}</span><span>Updated ${escapeHtml(formatDate(versionInfo.date))}</span><span>${readingMinutes(page.html.replace(/<[^>]+>/g, ' '))} min read</span></div>
      <div class="doc-missing" id="missing-page-notice" hidden></div>
      <div class="doc-content">
        ${page.html}
      </div>
      <div class="doc-edit"><a href="${editUrl}" target="_blank" rel="noopener noreferrer">${icon('pen', 14)} Edit this page on GitHub ↗</a></div>
      <nav class="doc-foot" aria-label="Documentation pages">${prev}${next}</nav>
    </article>
    <aside class="docs-toc" aria-label="On this page">
      <div class="toc-label">On this page</div>
      <div class="toc-links">
        ${tocHtml}
      </div>
      <div class="toc-card">
        <div class="tc-kicker">Wrong version?</div>
        <b>Choose another edition.</b>
        <p>Every smtp4dev release keeps its own docs snapshot.</p>
        <a href="${unversionedDocsUrl(activeSlug)}">Change docs version ${icon('arrow', 12)}</a>
      </div>
    </aside>`;
}

export function renderDocsPage({ docs, versionInfo, page, resolver, activeSlug, targetTitle, isHome = false }) {
  const version = versionInfo.tag;
  const latest = docs.latest;
  const isLatest = versionInfo.isLatest;
  let title;
  let description;
  let canonicalPath;
  let robots;
  if (resolver) {
    title = `${page.title} — choose a docs version — smtp4dev`;
    description = `Choose the smtp4dev documentation version for ${page.title}. Every release keeps its own documentation snapshot.`;
    canonicalPath = latest.pages.has(activeSlug) ? `docs/v${latest.tag}/${activeSlug ? activeSlug + '/' : ''}` : `docs/v${latest.tag}/`;
    robots = 'noindex,follow';
  } else if (isLatest) {
    title = page.slug === '' ? 'smtp4dev Documentation — installation, configuration and API' : `${page.title} — smtp4dev Documentation`;
    description = page.excerpt && page.excerpt.length >= 70 ? page.excerpt : `smtp4dev documentation: ${page.title} for the fake SMTP server used in development and testing. Setup, configuration and examples.`;
    canonicalPath = `docs/v${version}/${activeSlug ? activeSlug + '/' : ''}`;
    robots = page.hidden ? 'noindex,follow' : 'index,follow';
  } else {
    title = `${page.title} — smtp4dev docs v${version}`;
    description = page.excerpt && page.excerpt.length >= 70 ? page.excerpt : `smtp4dev v${version} documentation: ${page.title} for the fake SMTP server used in development and testing. Setup, configuration and examples.`;
    canonicalPath = `docs/v${version}/${activeSlug ? activeSlug + '/' : ''}`;
    robots = 'noindex,follow';
  }
  if (description.length > 158) description = description.slice(0, 155).trimEnd() + '…';

  const jsonLd = [
    {
      '@context': 'https://schema.org',
      '@type': 'TechArticle',
      headline: page.title,
      description,
      inLanguage: 'en',
      version: version,
      dateModified: versionInfo.date,
      url: absUrl(canonicalPath),
      author: { '@type': 'Organization', name: 'smtp4dev contributors' },
      publisher: { '@type': 'Organization', name: 'smtp4dev', logo: { '@type': 'ImageObject', url: absUrl('assets/brand/logo.png') } },
      isPartOf: { '@type': 'WebSite', name: 'smtp4dev', url: absUrl('') },
    },
    breadcrumbLd([
      { name: 'Home', path: '' },
      { name: 'Docs', path: `docs/v${version}/` },
      ...(page.slug ? [{ name: page.title, path: `docs/v${version}/${page.slug}/` }] : []),
    ]),
  ];

  const banner = !isLatest && !resolver
    ? `<div class="docs-banner">
    <div class="wrap">
      ${icon('clock', 16)}
      <span>You're viewing the <b>v${escapeHtml(version)}</b> documentation (${escapeHtml(formatDate(versionInfo.date))}). The latest docs are for <b>v${escapeHtml(latest.tag)}</b>.</span>
      <span class="banner-actions">
        <a href="${versionChoiceUrl(latest.tag, latest, activeSlug)}">Go to latest</a>
        <a class="banner-strong" href="${unversionedDocsUrl(activeSlug)}">Change version</a>
      </span>
    </div>
  </div>`
    : '';

  const bodyAttrs = `data-docs-base="${escapeHtml(href(`docs/v${version}/`))}" data-docs-version="${escapeHtml(version)}" data-latest-version="${escapeHtml(latest.tag)}" data-unversioned-docs="${escapeHtml(unversionedDocsUrl(''))}" data-active-slug="${escapeHtml(activeSlug)}"`;

  return `${head({
    title,
    description,
    canonicalPath,
    robots,
    ogType: 'article',
    jsonLd,
    bodyClass: `docs-page${resolver ? ' modal-open resolver' : ''}${isLatest ? '' : ' old-docs'}`,
    extraBodyAttrs: bodyAttrs,
  })}
<div class="docs-view">
  ${docsHeader({ versionInfo, activeSlug, resolver })}
  ${banner}
  <div class="wrap docs-shell">
    ${docsSidebar({ docs, versionInfo, activeSlug, resolver })}
    ${renderDocArticle({ docs, versionInfo, page, resolver, activeSlug })}
  </div>
  <footer class="docs-footer">
    <div class="wrap">
      <span>smtp4dev docs · v${escapeHtml(version)} · Updated ${escapeHtml(formatDate(versionInfo.date))}</span>
      <span><a href="${href('')}">Home</a> · <a href="${href('guides/')}">Email testing guides</a> · <a href="${GITHUB_URL}/issues" target="_blank" rel="noopener noreferrer">Report a docs issue ↗</a></span>
    </div>
  </footer>
</div>
${renderSearchDialog()}
${resolver ? versionModal({ targetSlug: activeSlug, targetTitle: targetTitle || page.title, docs }) : ''}
</body>
</html>`;
}
