import fs from 'node:fs';
import path from 'node:path';
import * as cheerio from 'cheerio';
import {
  BASE_PATH,
  DIST_DIR,
  GITHUB_REPO,
  absUrl,
  getDocsReleases,
  href,
} from './lib/common.mjs';
import { loadGuides } from './lib/guides.mjs';
import { loadIntegration } from './lib/integration.mjs';

const errors = [];
const fail = (msg) => errors.push(msg);
const checks = { html: 0, links: 0, anchors: 0, images: 0, jsonLd: 0 };

function walk(dir, base = dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walk(full, base));
    else out.push(path.relative(base, full).replaceAll('\\', '/'));
  }
  return out;
}

function resolveInternal(hrefValue, currentRel) {
  if (!hrefValue) return null;
  if (/^(https?:|mailto:|tel:|javascript:|data:|\/\/)/i.test(hrefValue)) return null;
  let raw = hrefValue;
  const hashIndex = raw.indexOf('#');
  const hash = hashIndex >= 0 ? raw.slice(hashIndex + 1) : '';
  raw = hashIndex >= 0 ? raw.slice(0, hashIndex) : raw;
  const qIndex = raw.indexOf('?');
  const query = qIndex >= 0 ? raw.slice(qIndex + 1) : '';
  raw = qIndex >= 0 ? raw.slice(0, qIndex) : raw;
  if (raw === '') return { same: true, hash, query };
  let rel;
  if (raw.startsWith(BASE_PATH)) rel = raw.slice(BASE_PATH.length);
  else if (raw.startsWith('/')) return { invalidRoot: true, raw };
  else rel = path.posix.join(path.posix.dirname(currentRel), raw);
  rel = path.posix.normalize(rel);
  if (rel.startsWith('..')) return { outside: true, raw };
  if (rel === '' || rel === '.') rel = '';
  let file = rel;
  if (file === '' || file.endsWith('/')) file = `${file}index.html`;
  return { file, rel, hash, query };
}

function checkJsonLd($, rel) {
  $('script[type="application/ld+json"]').each((_, el) => {
    checks.jsonLd += 1;
    try {
      const data = JSON.parse($(el).text());
      if (!data['@context'] || !data['@type']) fail(`${rel}: JSON-LD missing @context/@type`);
    } catch (error) {
      fail(`${rel}: invalid JSON-LD: ${error.message}`);
    }
  });
}

function main() {
  if (!fs.existsSync(DIST_DIR)) {
    console.error('dist/ does not exist. Run `npm run build` first.');
    process.exit(1);
  }
  const required = [
    'index.html', '404.html', '.nojekyll', 'robots.txt', 'sitemap.xml', 'search-index.json',
    'assets/site.css', 'assets/site.js', 'assets/brand/logo.png', 'assets/brand/logo-dark.png',
    'assets/brand/favicon.png', 'assets/og-image.png', 'assets/screenshots/message-detail-view.png',
    'guides/index.html', 'guides/integration-testing/index.html', 'docs/index.html',
  ];
  for (const f of required) {
    if (!fs.existsSync(path.join(DIST_DIR, f))) fail(`Missing required file: ${f}`);
  }

  const files = walk(DIST_DIR);
  const htmlFiles = files.filter((f) => f.endsWith('.html'));
  const htmlSet = new Set(htmlFiles);
  const docs = new Map();
  for (const rel of htmlFiles) {
    const $ = cheerio.load(fs.readFileSync(path.join(DIST_DIR, rel), 'utf8'));
    docs.set(rel, $);
  }

  function targetFor(result, currentRel) {
    if (!result) return null;
    if (result.same) return currentRel;
    return result.file;
  }

  // Every HTML page: metadata, assets, internal links, anchors and images.
  for (const rel of htmlFiles) {
    const $ = docs.get(rel);
    checks.html += 1;
    if (!$('title').text().trim()) fail(`${rel}: missing <title>`);
    if (/undefined|\[object Object\]/.test($('title').text())) fail(`${rel}: placeholder text in <title>`);
    const desc = $('meta[name="description"]').attr('content') || '';
    if (desc.length < 50) fail(`${rel}: meta description too short (${desc.length})`);
    if (desc.length > 170) fail(`${rel}: meta description too long (${desc.length})`);
    if (!$('link[rel="canonical"]').attr('href')) fail(`${rel}: missing canonical`);
    if (!$('link[rel="icon"]').length) fail(`${rel}: missing favicon`);
    if (!$('link[rel="stylesheet"]').length) fail(`${rel}: missing stylesheet`);
    if (!$('script[src]').length) fail(`${rel}: missing script`);
    if (!$('img[src*="logo.png"]').length) fail(`${rel}: real logo image is not present`);
    if (!$('h1').length) fail(`${rel}: missing <h1>`);
    checkJsonLd($, rel);

    $('a[href]').each((_, el) => {
      const hrefValue = $(el).attr('href');
      if (!hrefValue) return;
      checks.links += 1;
      if (/\.md($|#|\?)/i.test(hrefValue) && !/^https?:/i.test(hrefValue)) fail(`${rel}: unresolved markdown link ${hrefValue}`);
      const result = resolveInternal(hrefValue, rel);
      if (!result) return;
      if (result.invalidRoot || result.outside) {
        fail(`${rel}: internal link outside base path: ${hrefValue}`);
        return;
      }
      const target = targetFor(result, rel);
      const full = path.join(DIST_DIR, target);
      if (!fs.existsSync(full) || fs.statSync(full).isDirectory()) {
        fail(`${rel}: broken internal link ${hrefValue} -> ${target}`);
        return;
      }
      if (result.hash) {
        const targetDoc = docs.get(target);
        if (!targetDoc) {
          fail(`${rel}: anchor target is not an HTML page: ${hrefValue}`);
          return;
        }
        let id = result.hash;
        try { id = decodeURIComponent(id); } catch { /* keep raw */ }
        const escaped = id.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
        if (!targetDoc(`[id="${escaped}"]`).length) fail(`${rel}: missing anchor #${id} in ${target} (from ${hrefValue})`);
        else checks.anchors += 1;
      }
    });

    $('img[src]').each((_, el) => {
      const src = $(el).attr('src');
      if (!src) return;
      checks.images += 1;
      if ($(el).attr('alt') === undefined) fail(`${rel}: image without alt: ${src}`);
      const result = resolveInternal(src, rel);
      if (!result) return;
      if (result.invalidRoot || result.outside) {
        fail(`${rel}: image outside base path: ${src}`);
        return;
      }
      const target = targetFor(result, rel);
      if (!fs.existsSync(path.join(DIST_DIR, target))) fail(`${rel}: broken image ${src} -> ${target}`);
    });

    $('link[rel="stylesheet"][href], script[src]').each((_, el) => {
      const value = $(el).attr('href') || $(el).attr('src');
      const result = resolveInternal(value, rel);
      if (!result) return;
      const target = targetFor(result, rel);
      if (!fs.existsSync(path.join(DIST_DIR, target))) fail(`${rel}: missing asset ${value}`);
    });
  }

  // Home page.
  {
    const $ = docs.get('index.html');
    if ($('.feature').length !== 6) fail(`Home: expected 6 feature cards, got ${$('.feature').length}`);
    if ($('.platform-card').length !== 6) fail(`Home: expected 6 install platform cards, got ${$('.platform-card').length}`);
    if ($('.platform-card a[href*="/releases/download/"]').length < 8) fail('Home: install platform cards are missing direct release download links');
    if ($('.install-head').length !== 1) fail('Home: missing install section heading');
    if ($('.mini-guide').length !== 6) fail(`Home: expected 6 featured guides, got ${$('.mini-guide').length}`);
    if ($('.shot-card img').length < 3) fail('Home: screenshot gallery is empty');
    if ($('.faq-item').length !== 6) fail(`Home: expected 6 FAQ items, got ${$('.faq-item').length}`);
    if (!$('.hero h1').text().includes('Catch every email')) fail('Home: hero heading changed unexpectedly');
    const ld = $('script[type="application/ld+json"]').map((_, el) => JSON.parse($(el).text())).get();
    if (!ld.some((x) => x['@type'] === 'SoftwareApplication')) fail('Home: missing SoftwareApplication JSON-LD');
    if (!ld.some((x) => x['@type'] === 'FAQPage')) fail('Home: missing FAQPage JSON-LD');
  }

  // Docs snapshots.
  const releases = getDocsReleases();
  const latest = releases[0];
  if (!latest) fail('No docs releases found');
  let docsPages = 0;
  for (const release of releases) {
    const versionDir = `docs/v${release.tag}/`;
    const versionHtml = htmlFiles.filter((f) => f.startsWith(versionDir));
    if (!versionHtml.some((f) => f === `${versionDir}index.html`)) fail(`Docs: missing index for v${release.tag}`);
    for (const rel of versionHtml) {
      const $ = docs.get(rel);
      docsPages += 1;
      const robots = $('meta[name="robots"]').attr('content') || '';
      const canonical = $('link[rel="canonical"]').attr('href') || '';
      if (release.tag === latest.tag) {
        if (!rel.includes('/stress-test-memory-leak/') && !rel.includes('/home/') && !rel.includes('/tui/') && robots !== 'index,follow') {
          fail(`${rel}: latest docs page should be indexable (robots=${robots})`);
        }
        if (!canonical.includes(`/docs/v${latest.tag}/`)) fail(`${rel}: canonical does not point at latest version: ${canonical}`);
      } else if (robots !== 'noindex,follow') {
        fail(`${rel}: older docs page should be noindex,follow (found ${robots})`);
      }
      if ($('#version-dialog').length) fail(`${rel}: versioned docs page should not contain the version dialog`);
      if (!$('.docs-side .side-link').length) fail(`${rel}: docs sidebar is empty`);
    }
  }

  // Unversioned resolver pages.
  const unversionedDocs = htmlFiles.filter((f) => f.startsWith('docs/') && !/^docs\/v[\d.]+\//.test(f));
  for (const rel of unversionedDocs) {
    const $ = docs.get(rel);
    const robots = $('meta[name="robots"]').attr('content') || '';
    const canonical = $('link[rel="canonical"]').attr('href') || '';
    if (robots !== 'noindex,follow') fail(`${rel}: unversioned docs page should be noindex,follow`);
    if (!canonical.startsWith(absUrl(`docs/v${latest.tag}/`))) fail(`${rel}: canonical does not point to latest version: ${canonical}`);
    if (!$('body').hasClass('modal-open')) fail(`${rel}: body is not in modal-open state`);
    const dialog = $('#version-dialog');
    if (!dialog.length) { fail(`${rel}: missing #version-dialog`); continue; }
    if (dialog.attr('role') !== 'dialog' || dialog.attr('aria-modal') !== 'true') fail(`${rel}: version dialog lacks dialog semantics`);
    const options = dialog.find('.version-option');
    if (options.length !== releases.length) fail(`${rel}: expected ${releases.length} version options, got ${options.length}`);
    if (!dialog.find('.version-option.latest').length) fail(`${rel}: version dialog has no latest option`);
    options.each((_, el) => {
      const hrefValue = $(el).attr('href');
      const result = resolveInternal(hrefValue, rel);
      if (!result || result.invalidRoot || result.outside) { fail(`${rel}: bad version option href ${hrefValue}`); return; }
      if (!fs.existsSync(path.join(DIST_DIR, result.file))) fail(`${rel}: version option points to missing page ${hrefValue}`);
    });
    const closeHref = dialog.find('.modal-x').attr('href');
    if (!closeHref || !closeHref.includes(`/docs/v${latest.tag}/`)) fail(`${rel}: modal close link should lead to the latest versioned page`);
  }
  if (!htmlFiles.some((f) => f === 'docs/installation/index.html')) fail('Docs: missing unversioned installation resolver page');

  // Guides and tested integration-testing articles.
  const guidesData = loadGuides();
  const integration = loadIntegration(guidesData);
  const guideFiles = htmlFiles.filter((f) => /^guides\/(?!integration-testing\/)[^/]+\/index\.html$/.test(f));
  if (guideFiles.length !== guidesData.guides.length) fail(`Guides: expected ${guidesData.guides.length} guide pages, got ${guideFiles.length}`);
  {
    const $ = docs.get('guides/index.html');
    if ($('[data-guide-card]').length !== guidesData.guides.length) fail(`Guides index: expected ${guidesData.guides.length} cards, got $('[data-guide-card]').length`);
    if ($('.guide-category').length !== guidesData.categories.length) fail(`Guides index: expected ${guidesData.categories.length} category sections`);
    if (!$('#guide-filter').length) fail('Guides index: missing filter input');
    if ($('.integration-promo .ipc-chips a').length < 6) fail('Guides index: integration testing promo is missing');
    const ld = $('script[type="application/ld+json"]').map((_, el) => JSON.parse($(el).text())).get();
    const collection = ld.find((x) => x['@type'] === 'CollectionPage');
    if (!collection || collection.mainEntity.numberOfItems !== guidesData.guides.length) fail('Guides index: CollectionPage JSON-LD missing or wrong count');
  }
  for (const g of guidesData.guides) {
    const rel = `guides/${g.slug}/index.html`;
    const $ = docs.get(rel);
    if (!$) { fail(`Missing guide page ${rel}`); continue; }
    if ($('h1').length !== 1) fail(`${rel}: expected exactly one h1, got ${$('h1').length}`);
    if (!$('.snippet .code-pre code').text().trim()) fail(`${rel}: snippet code missing`);
    if ($('.guide-step').length !== g.steps.length) fail(`${rel}: step count mismatch`);
    if ($('.source-card').length !== g.officialDocs.length) fail(`${rel}: official docs count mismatch`);
    const ld = $('script[type="application/ld+json"]').map((_, el) => JSON.parse($(el).text())).get();
    if (!ld.some((x) => x['@type'] === 'TechArticle' && x.headline === g.h1)) fail(`${rel}: missing TechArticle JSON-LD`);
    const desc = $('meta[name="description"]').attr('content') || '';
    if (desc.length < 110 || desc.length > 160) fail(`${rel}: meta description length ${desc.length}`);
    if ($('.guide-hero .smtp-card').length !== 1) fail(`${rel}: missing SMTP settings card`);
    if ($('.guide-aside').length !== 1 && $('.related-guides').length !== 1) fail(`${rel}: missing sidebar/related section`);
    if (integration.byGuideSlug.has(g.slug) && $('.guide-testing-link').length !== 1) fail(`${rel}: missing link to its integration testing article`);
  }

  // Tested integration-testing articles.
  const integrationFiles = htmlFiles.filter((f) => /^guides\/integration-testing\/[^/]+\/index\.html$/.test(f));
  if (integrationFiles.length !== integration.articles.length) fail(`Integration guides: expected ${integration.articles.length} articles, got ${integrationFiles.length}`);
  {
    const rel = 'guides/integration-testing/index.html';
    const $ = docs.get(rel);
    if ($('.it-card').length !== integration.articles.length) fail(`${rel}: expected ${integration.articles.length} cards, got ${$('.it-card').length}`);
    if ($('.it-group').length !== integration.groups.length) fail(`${rel}: expected ${integration.groups.length} groups`);
    if ($('.it-compare-table tbody tr').length < 4) fail(`${rel}: CLI vs API comparison table is incomplete`);
    const ld = $('script[type="application/ld+json"]').map((_, el) => JSON.parse($(el).text())).get();
    const collection = ld.find((x) => x['@type'] === 'CollectionPage');
    if (!collection || collection.mainEntity.numberOfItems !== integration.articles.length) fail(`${rel}: CollectionPage JSON-LD missing or wrong count`);
  }
  for (const a of integration.articles) {
    const rel = `guides/integration-testing/${a.slug}/index.html`;
    const $ = docs.get(rel);
    if (!$) { fail(`Missing integration article ${rel}`); continue; }
    if ($('h1').length !== 1 || !$('h1').text().includes('smtp4dev')) fail(`${rel}: bad h1`);
    if ($('.verified-card').length !== 1) fail(`${rel}: missing verified test run card`);
    if ($('.it-option-cli').length !== 1 || $('.it-option-api').length !== 1) fail(`${rel}: missing CLI/API option cards`);
    const mainText = $('.it-main').text();
    if (!$('#cli .code-file').length || !$('#api .code-file').length) fail(`${rel}: missing CLI or API test file block`);
    if (!mainText.includes('delivertostdout') || !mainText.includes('exitafter')) fail(`${rel}: page does not show --delivertostdout/--exitafter`);
    if (!mainText.includes('/api/Messages')) fail(`${rel}: page does not show /api/Messages usage`);
    if ($('#app > .code-file').length !== a.appFiles.length) fail(`${rel}: app file count mismatch`);
    if (a.supportFiles.length && $(`#app .support-files .code-file`).length !== a.supportFiles.length) fail(`${rel}: support file count mismatch`);
    if ($('#run .it-result-card').length !== 1) fail(`${rel}: missing actual test run card`);
    if ($('#official-docs .source-card').length !== a.officialDocs.length) fail(`${rel}: official docs count mismatch`);
    const desc = $('meta[name="description"]').attr('content') || '';
    if (desc.length < 110 || desc.length > 160) fail(`${rel}: meta description length ${desc.length}`);
    const ld = $('script[type="application/ld+json"]').map((_, el) => JSON.parse($(el).text())).get();
    if (!ld.some((x) => x['@type'] === 'TechArticle' && x.headline === a.metaTitle && x.dateModified === a.verifiedDate)) fail(`${rel}: missing TechArticle JSON-LD`);
  }
  // Search index.
  {
    const index = JSON.parse(fs.readFileSync(path.join(DIST_DIR, 'search-index.json'), 'utf8'));
    const entries = index.entries || [];
    const guideEntries = entries.filter((e) => e.type === 'guide');
    if (guideEntries.length !== guidesData.guides.length) fail(`Search index: expected ${guidesData.guides.length} guide entries, got ${guideEntries.length}`);
    const docEntries = entries.filter((e) => e.type === 'docs');
    const hiddenSlugs = new Set(['home', 'tui', 'stress-test-memory-leak']);
    if (docEntries.length < 10) fail(`Search index: only ${docEntries.length} docs entries`);
    if (docEntries.some((e) => hiddenSlugs.has(e.slug))) fail('Search index: hidden docs pages should not be indexed');
    for (const e of docEntries) {
      const target = `docs/v${latest.tag}/${e.slug ? `${e.slug}/` : ''}index.html`;
      if (!htmlSet.has(target)) fail(`Search index: docs entry ${e.slug} points to missing ${target}`);
      if (!Array.isArray(e.versions) || !e.versions.includes(latest.tag)) fail(`Search index: docs entry ${e.slug} lacks version metadata`);
      for (const tag of e.versions || []) {
        if (!htmlSet.has(`docs/v${tag}/${e.slug ? `${e.slug}/` : ''}index.html`)) fail(`Search index: ${e.slug} claims missing v${tag} page`);
      }
    }
    for (const e of guideEntries) {
      if (!htmlSet.has(`guides/${e.slug}/index.html`)) fail(`Search index: guide entry ${e.slug} has no page`);
    }
    const integrationEntries = entries.filter((e) => e.type === 'integration');
    if (integrationEntries.length !== integration.articles.length) fail(`Search index: expected ${integration.articles.length} integration entries, got ${integrationEntries.length}`);
    for (const e of integrationEntries) {
      if (!htmlSet.has(`guides/integration-testing/${e.slug}/index.html`)) fail(`Search index: integration entry ${e.slug} has no page`);
    }
  }

  // Sitemap and robots.
  {
    const sitemap = fs.readFileSync(path.join(DIST_DIR, 'sitemap.xml'), 'utf8');
    const locs = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]);
    if (locs.length < guidesData.guides.length + 5) fail(`Sitemap too small (${locs.length} URLs)`);
    for (const loc of locs) {
      if (!loc.startsWith(absUrl(''))) { fail(`Sitemap URL outside origin: ${loc}`); continue; }
      let rel = loc.slice(absUrl('').length);
      if (rel === '' || rel.endsWith('/')) rel += 'index.html';
      if (!htmlSet.has(rel)) fail(`Sitemap URL has no generated page: ${loc}`);
    }
    const robots = fs.readFileSync(path.join(DIST_DIR, 'robots.txt'), 'utf8');
    if (!robots.includes(absUrl('sitemap.xml'))) fail('robots.txt does not reference the sitemap');
  }

  if (errors.length) {
    console.error(`\n✗ ${errors.length} check(s) failed:`);
    for (const e of errors.slice(0, 60)) console.error(`  - ${e}`);
    if (errors.length > 60) console.error(`  …and ${errors.length - 60} more`);
    process.exit(1);
  }
  console.log(`✓ Site checks passed`);
  console.log(`  html pages:    ${checks.html}`);
  console.log(`  links checked: ${checks.links}`);
  console.log(`  anchors:       ${checks.anchors}`);
  console.log(`  images:        ${checks.images}`);
  console.log(`  JSON-LD blocks:${checks.jsonLd}`);
  console.log(`  docs versions: ${releases.length}, docs pages: ${docsPages + unversionedDocs.length}`);
  console.log(`  guides:        ${guidesData.guides.length}`);
}

main();
