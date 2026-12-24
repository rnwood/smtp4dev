import fs from 'node:fs';
import path from 'node:path';
import {
  BASE_PATH,
  DIST_DIR,
  PUBLIC_DIR,
  RELEASES_URL,
  SITE_DIR,
  SITE_ORIGIN,
  SRC_DIR,
  absUrl,
  copyDir,
  formatDate,
  href,
  writeFile,
} from './lib/common.mjs';
import { docsOutputPath, prepareDocs } from './lib/docs.mjs';
import { loadGuides } from './lib/guides.mjs';
import { loadIntegration } from './lib/integration.mjs';
import { renderIntegrationArticle, renderIntegrationIndex } from './lib/integration-pages.mjs';
import { render404, renderGuidePage, renderGuidesIndex, renderHome } from './lib/pages.mjs';
import { renderDocsPage } from './lib/templates.mjs';

function buildAssets() {
  fs.rmSync(DIST_DIR, { recursive: true, force: true });
  fs.mkdirSync(DIST_DIR, { recursive: true });
  copyDir(PUBLIC_DIR, DIST_DIR);
  fs.copyFileSync(path.join(SRC_DIR, 'styles', 'site.css'), path.join(DIST_DIR, 'assets', 'site.css'));
  fs.copyFileSync(path.join(SRC_DIR, 'client', 'site.js'), path.join(DIST_DIR, 'assets', 'site.js'));
  writeFile('.nojekyll', '');
}

function buildSearchIndex(docs, guidesData, integration) {
  const latest = docs.latest;
  const entries = [];
  const orderedSlugs = latest.flatNav.map((item) => item.slug);
  orderedSlugs.push(...[...latest.pages.keys()].filter((slug) => !orderedSlugs.includes(slug) && !latest.pages.get(slug).hidden));
  for (const slug of orderedSlugs) {
    const page = latest.pages.get(slug);
    if (!page) continue;
    entries.push({
      type: 'docs',
      title: page.title,
      slug: page.slug,
      section: page.group || '',
      excerpt: page.excerpt,
      // Lets the search palette stay on the current docs version only when that
      // version actually contains the page; otherwise it opens the version picker.
      versions: docs.versions.filter((v) => v.pages.has(page.slug)).map((v) => v.tag),
    });
  }
  for (const g of guidesData.guides) {
    entries.push({
      type: 'guide',
      title: g.h1,
      slug: g.slug,
      category: g.categoryName,
      excerpt: g.short,
      keywords: [g.name, g.slug, g.metaTitle, g.intro].join(' '),
    });
  }
  for (const a of integration.articles) {
    entries.push({
      type: 'integration',
      title: a.metaTitle,
      slug: a.slug,
      path: `guides/integration-testing/${a.slug}/`,
      category: a.groupMeta.title,
      excerpt: a.cardText,
      keywords: [a.name, a.displayName, a.testRunner, a.intro, 'integration testing', 'CLI', 'API'].join(' '),
    });
  }
  writeFile('search-index.json', JSON.stringify({ generatedAt: new Date().toISOString(), entries }, null, 2));
  return entries;
}

function xmlEscape(value) {
  return String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
}

function buildSitemap({ docs, guidesData, integration }) {
  const latest = docs.latest;
  const today = new Date().toISOString().slice(0, 10);
  const urls = [];
  const add = (relPath, lastmod, changefreq, priority) => {
    urls.push(`  <url>\n    <loc>${xmlEscape(absUrl(relPath))}</loc>\n    <lastmod>${lastmod}</lastmod>\n    <changefreq>${changefreq}</changefreq>\n    <priority>${priority}</priority>\n  </url>`);
  };
  add('', latest.date, 'weekly', '1.0');
  add('guides/', today, 'weekly', '0.9');
  for (const g of guidesData.guides) add(`guides/${g.slug}/`, today, 'monthly', '0.7');
  add('guides/integration-testing/', today, 'weekly', '0.8');
  for (const a of integration.articles) add(`guides/integration-testing/${a.slug}/`, today, 'monthly', '0.7');
  add(`docs/v${latest.tag}/`, latest.date, 'weekly', '0.8');
  for (const item of latest.flatNav) add(`docs/v${latest.tag}/${item.slug ? item.slug + '/' : ''}`, latest.date, 'monthly', '0.6');
  writeFile(
    'sitemap.xml',
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join('\n')}\n</urlset>\n`
  );
  writeFile(
    'robots.txt',
    `User-agent: *\nAllow: /\n\nSitemap: ${absUrl('sitemap.xml')}\n`
  );
}

function buildDocs(docs) {
  let count = 0;
  // Versioned snapshots: only pages from the latest release are indexable.
  for (const versionInfo of docs.versions) {
    for (const page of versionInfo.pages.values()) {
      const html = renderDocsPage({
        docs,
        versionInfo,
        page,
        resolver: false,
        activeSlug: page.slug,
        targetTitle: page.title,
      });
      writeFile(docsOutputPath(versionInfo.tag, page.slug), html);
      count += 1;
    }
  }

  // Unversioned resolver pages: always show the version dialog over the latest page.
  const latest = docs.latest;
  for (const slug of docs.allSlugs) {
    const page = latest.pages.get(slug) || {
      slug,
      title: docs.targetTitles.get(slug) || 'Documentation',
      html: '<p>This page is not included in the latest documentation. Choose a version above to see whether it exists in an earlier release, or browse the latest pages from the sidebar.</p>',
      toc: [],
      excerpt: '',
      group: '',
      hidden: true,
      relPath: '',
      prev: null,
      next: null,
    };
    const html = renderDocsPage({
      docs,
      versionInfo: latest,
      page,
      resolver: true,
      activeSlug: slug,
      targetTitle: slug === '' ? 'Documentation home' : docs.targetTitles.get(slug) || page.title,
    });
    writeFile(docsOutputPath('unversioned', slug), html);
    count += 1;
  }
  return count;
}

function main() {
  const started = Date.now();
  buildAssets();

  const docs = prepareDocs();
  const guidesData = loadGuides();
  const integration = loadIntegration(guidesData);

  writeFile('index.html', renderHome({ docs, guidesData, integration }));
  const docsCount = buildDocs(docs);

  writeFile('guides/index.html', renderGuidesIndex({ docs, guidesData, integration }));
  for (const guide of guidesData.guides) {
    writeFile(path.join('guides', guide.slug, 'index.html'), renderGuidePage({ docs, guidesData, guide, integration }));
  }

  writeFile('guides/integration-testing/index.html', renderIntegrationIndex({ docs, guidesData, integration }));
  for (const article of integration.articles) {
    writeFile(path.join('guides', 'integration-testing', article.slug, 'index.html'), renderIntegrationArticle({ docs, guidesData, integration, article }));
  }

  writeFile('404.html', render404({ docs }));
  const searchEntries = buildSearchIndex(docs, guidesData, integration);
  buildSitemap({ docs, guidesData, integration });

  const latest = docs.latest;
  console.log(`smtp4dev website built in ${Date.now() - started} ms`);
  console.log(`  base path: ${BASE_PATH}`);
  console.log(`  origin:    ${SITE_ORIGIN}`);
  console.log(`  docs:      ${docs.versions.length} versions (latest v${latest.tag}), ${docsCount} HTML pages`);
  console.log(`  guides:    ${guidesData.guides.length} guides in ${guidesData.categories.length} categories`);
  console.log(`  testing:   ${integration.articles.length} tested integration guides (CLI + API), ${integration.articles.length * 2} executed tests`);
  console.log(`  search:    ${searchEntries.length} entries`);
  console.log(`  indexable: home, guides, ${latest.pages.size} latest docs pages, ${guidesData.guides.length} guides`);
  console.log(`  output:    ${DIST_DIR}`);
}

main();
