import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import * as cheerio from 'cheerio';
import GithubSlugger from 'github-slugger';
import {
  DIST_DIR,
  GITHUB_REPO,
  REPO_ROOT,
  docsSlugFromPath,
  escapeHtml,
  getDocsReleases,
  git,
  href,
  writeFile,
} from './common.mjs';
import { enhanceCodeBlocks, renderMarkdown } from './markdown.mjs';

/**
 * Curated sidebar. Labels are stable across versions; missing pages are simply
 * omitted for older snapshots. The first existing path in `paths` wins.
 */
const DOC_NAV = [
  {
    title: 'Getting started',
    items: [
      { paths: ['README.md'], label: 'Documentation home' },
      { paths: ['Getting-Started.md'], label: 'Getting Started' },
      { paths: ['Installation.md'], label: 'Installation' },
      { paths: ['Web-Interface.md'], label: 'Web Interface' },
      { paths: ['Desktop-App.md'], label: 'Desktop App' },
      { paths: ['TUI-Terminal.Gui.md', 'TUI.md'], label: 'TUI mode' },
    ],
  },
  {
    title: 'Configuration',
    items: [
      { paths: ['Configuration.md'], label: 'Configuration' },
      { paths: ['Configuration-Reference.md'], label: 'Configuration Reference' },
      { paths: ['Configuring-Clients.md'], label: 'Configuring Clients' },
      { paths: ['TLS-SSL-for-SMTP.md'], label: 'SMTP TLS / SSL' },
      { paths: ['HTTPS-TLS-SSL-for-the-web-interface.md'], label: 'HTTPS for Web Interface' },
      { paths: ['Relay-and-Scripting.md'], label: 'Relay and Scripting' },
      { paths: ['IMAP-and-POP3.md'], label: 'IMAP and POP3' },
      { paths: ['Security-and-Authentication.md'], label: 'Security and Authentication' },
      { paths: ['Docker-Security.md'], label: 'Docker Security' },
    ],
  },
  {
    title: 'Integration',
    items: [
      { paths: ['API.md'], label: 'REST API' },
      { paths: ['Testing.md'], label: 'Testing Guide' },
    ],
  },
  {
    title: 'Contributing',
    items: [
      { paths: ['dev/README.md'], label: 'Developer docs' },
      { paths: ['dev/development-guide.md'], label: 'Development Guide' },
      { paths: ['dev/release-guide.md'], label: 'Maintainer and Release Guide' },
      { paths: ['dev/pr-failure-notifications.md', 'dev/azure-devops-pr-notifications.md'], label: 'PR failure notifications' },
      { paths: ['dev/pr-title-validation.md'], label: 'PR title validation' },
      { paths: ['dev/CLA_MANAGEMENT.md'], label: 'CLA management' },
      { paths: ['dev/stress-test-memory-leak.md'], label: 'Memory leak stress test' },
    ],
  },
];

/** Pages that are built but intentionally not linked from the sidebar. */
const HIDDEN_PAGES = new Set(['Home.md', 'TUI.md', 'stress-test-memory-leak.md']);

export function versionedDocsPath(version, slug = '') {
  const clean = String(slug || '').replace(/^\/+|\/+$/g, '');
  return `docs/v${version}/${clean ? clean + '/' : ''}`;
}

export function unversionedDocsPath(slug = '') {
  const clean = String(slug || '').replace(/^\/+|\/+$/g, '');
  return `docs/${clean ? clean + '/' : ''}`;
}

export function versionedDocsUrl(version, slug = '') {
  return href(versionedDocsPath(version, slug));
}

export function unversionedDocsUrl(slug = '') {
  return href(unversionedDocsPath(slug));
}

export function versionChoiceUrl(version, target, slug) {
  if (target.pages.has(slug)) return versionedDocsUrl(version, slug);
  const base = versionedDocsUrl(version, '');
  return `${base}?missing=${encodeURIComponent(slug || 'index')}`;
}

function walkFiles(dir, base = dir) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkFiles(full, base));
    else out.push(path.relative(base, full).replaceAll('\\', '/'));
  }
  return out;
}

function githubBlobUrl(tag, repoPath, isDir = false) {
  const clean = repoPath.replace(/^\/+/, '').replace(/\/+$/, '');
  return `https://github.com/${GITHUB_REPO}/${isDir ? 'tree' : 'blob'}/${tag}/${clean}`;
}

function firstText($, el) {
  return $(el).text().replace(/\s+/g, ' ').trim();
}

function processMarkdownPage({ markdown, relPath, version, pagesByRel }, docFiles) {
  const html = renderMarkdown(markdown);
  const $ = cheerio.load(`<div id="doc-root">${html}</div>`);
  const $root = $('#doc-root');
  const slugger = new GithubSlugger();

  // Pull the first H1 out as the page title (many docs pages don't have one,
  // in which case the curated label is used).
  let title = '';
  const $h1 = $root.find('h1').first();
  if ($h1.length) {
    title = firstText($, $h1);
    $h1.remove();
  }

  // Rewrite relative links and images against this immutable snapshot.
  const sourceDir = path.posix.dirname(relPath);
  $root.find('a[href]').each((_, el) => {
    const $a = $(el);
    const original = $a.attr('href') || '';
    if (!original || original.startsWith('#') || /^(https?:|mailto:|tel:|data:|\/\/)/i.test(original)) {
      if (/^https?:\/\//i.test(original)) {
        $a.attr('target', '_blank').attr('rel', 'noopener noreferrer');
      }
      return;
    }
    const hashIndex = original.indexOf('#');
    const pathPart = hashIndex >= 0 ? original.slice(0, hashIndex) : original;
    const hash = hashIndex >= 0 ? original.slice(hashIndex) : '';
    if (!pathPart) return;
    const resolved = path.posix.normalize(path.posix.join(sourceDir === '.' ? '' : sourceDir, pathPart));
    if (resolved.startsWith('..')) {
      const repoPath = path.posix.normalize(path.posix.join('docs', resolved));
      const isDir = pathPart.endsWith('/') && !/\.[a-z0-9]+$/i.test(pathPart);
      $a.attr('href', githubBlobUrl(version, repoPath, isDir)).attr('target', '_blank').attr('rel', 'noopener noreferrer');
      return;
    }
    if (/\.md$/i.test(resolved) || pathPart.endsWith('/')) {
      const targetFile = /\.md$/i.test(resolved) ? resolved : path.posix.join(resolved, 'README.md');
      if (docFiles.has(targetFile)) {
        $a.attr('href', href(versionedDocsPath(version, docsSlugFromPath(targetFile))) + hash);
      } else {
        // The snapshot links to a markdown file that does not exist in this
        // release (for example docs/dev/enhanced-coverage-reports.md). Send
        // readers to the docs tree for this tag instead of a dead GitHub blob.
        $a.attr('href', githubBlobUrl(version, 'docs', true)).attr('target', '_blank').attr('rel', 'noopener noreferrer');
      }
      return;
    }
  });

  let imageIndex = 0;
  $root.find('img[src]').each((_, el) => {
    const $img = $(el);
    const original = $img.attr('src') || '';
    if (!original || /^(https?:|data:|\/\/)/i.test(original)) return;
    const resolved = path.posix.normalize(path.posix.join(sourceDir === '.' ? '' : sourceDir, original));
    if (resolved.startsWith('..')) {
      const repoPath = path.posix.normalize(path.posix.join('docs', resolved));
      $img.attr('src', `https://raw.githubusercontent.com/${GITHUB_REPO}/${version}/${repoPath}`);
    } else {
      $img.attr('src', href(`docs/v${version}/assets/${resolved}`));
    }
    if (imageIndex > 0) $img.attr('loading', 'lazy');
    $img.attr('decoding', 'async');
    imageIndex += 1;
  });

  // Heading IDs + table of contents (h2/h3), using GitHub-compatible slugs.
  const toc = [];
  $root.find('h2, h3').each((_, el) => {
    const $h = $(el);
    if ($h.closest('pre').length) return;
    const text = firstText($, el);
    if (!text) return;
    const id = slugger.slug(text);
    $h.attr('id', id);
    toc.push({ id, text, level: $h[0].tagName.toLowerCase() === 'h2' ? 2 : 3 });
  });
  $root.find('h4').each((_, el) => {
    const $h = $(el);
    const text = firstText($, el);
    if (text) $h.attr('id', slugger.slug(text));
  });

  $root.find('table').wrap('<div class="table-wrap"></div>');
  enhanceCodeBlocks($);

  // Excerpt from the first real paragraph.
  const firstP = $root.find('p').first();
  const excerpt = (firstP.length ? firstP.text() : $root.text()).replace(/\s+/g, ' ').trim().slice(0, 156);

  return {
    title,
    html: $root.html(),
    toc,
    excerpt,
    slug: docsSlugFromPath(relPath),
    relPath,
  };
}

function resolveNav(pagesByRel) {
  const used = new Set();
  const groups = [];
  for (const group of DOC_NAV) {
    const items = [];
    for (const item of group.items) {
      const relPath = item.paths.find((p) => pagesByRel.has(p));
      if (!relPath || used.has(relPath)) continue;
      used.add(relPath);
      const page = pagesByRel.get(relPath);
      items.push({ label: item.label, title: page.title, slug: page.slug, relPath });
    }
    if (items.length) groups.push({ title: group.title, items });
  }
  const extras = [...pagesByRel.keys()]
    .filter((rel) => !used.has(rel) && !HIDDEN_PAGES.has(rel))
    .sort();
  if (extras.length) {
    groups.push({
      title: 'More',
      items: extras.map((rel) => {
        const page = pagesByRel.get(rel);
        return { label: page.title, title: page.title, slug: page.slug, relPath: rel };
      }),
    });
  }
  return groups;
}

/** Extract a tag's docs/ folder into a temp dir and build its pages + assets. */
function prepareRelease(release, tmpRoot) {
  const extractDir = path.join(tmpRoot, release.version);
  fs.mkdirSync(extractDir, { recursive: true });
  const archive = path.join(tmpRoot, `${release.version}.tar`);
  git(['archive', '--format=tar', `--output=${archive}`, release.tag, 'docs']);
  execFileSync('tar', ['-xf', archive, '-C', extractDir], { stdio: ['ignore', 'ignore', 'pipe'] });
  fs.rmSync(archive, { force: true });
  const docsDir = path.join(extractDir, 'docs');
  const allFiles = walkFiles(docsDir);
  const docFiles = new Set(allFiles.filter((f) => f.endsWith('.md')));
  const pagesByRel = new Map();
  const pages = new Map();
  const navLabels = new Map();
  for (const group of DOC_NAV) {
    for (const item of group.items) {
      for (const p of item.paths) navLabels.set(p, item.label);
    }
  }

  for (const relPath of [...docFiles].sort()) {
    const markdown = fs.readFileSync(path.join(docsDir, relPath), 'utf8').replace(/^\uFEFF/, '');
    const processed = processMarkdownPage({ markdown, relPath, version: release.tag, pagesByRel }, docFiles);
    const slug = processed.slug;
    const title = processed.title || navLabels.get(relPath) || path.posix.basename(relPath, '.md').replace(/[-_]/g, ' ');
    const page = {
      ...processed,
      title,
      navLabel: navLabels.get(relPath) || title,
      hidden: HIDDEN_PAGES.has(relPath),
      version: release.tag,
    };
    if (pages.has(slug)) {
      // Extremely unlikely, but avoid silently overwriting a page.
      throw new Error(`Duplicate docs slug "${slug}" in ${release.tag}: ${pages.get(slug).relPath} and ${relPath}`);
    }
    pages.set(slug, page);
    pagesByRel.set(relPath, page);
  }

  const nav = resolveNav(pagesByRel);
  const flatNav = nav.flatMap((g) => g.items.map((i) => ({ ...i, group: g.title })));
  flatNav.forEach((item, index) => {
    const page = pages.get(item.slug);
    page.group = item.group;
    page.navIndex = index;
    page.prev = index > 0 ? flatNav[index - 1] : null;
    page.next = index < flatNav.length - 1 ? flatNav[index + 1] : null;
  });

  // Copy every non-markdown docs file into the version's immutable asset folder.
  const assets = [];
  for (const rel of allFiles.filter((f) => !f.endsWith('.md'))) {
    const from = path.join(docsDir, rel);
    const to = path.join(DIST_DIR, 'docs', `v${release.tag}`, 'assets', rel);
    fs.mkdirSync(path.dirname(to), { recursive: true });
    fs.copyFileSync(from, to);
    assets.push(rel);
  }

  return { ...release, pages, nav, flatNav, assets };
}

export function prepareDocs() {
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'smtp4dev-docs-'));
  try {
    const releases = getDocsReleases();
    if (!releases.length) throw new Error('No stable git tags with a docs/ folder were found. Fetch tags (git fetch --tags).');
    const versions = releases.map((release, index) => {
      const prepared = prepareRelease(release, tmpRoot);
      prepared.isLatest = index === 0;
      return prepared;
    });
    const latest = versions[0];
    const allSlugs = new Set();
    for (const v of versions) for (const slug of v.pages.keys()) allSlugs.add(slug);
    const targetTitles = new Map();
    for (const slug of allSlugs) {
      const inLatest = latest.pages.get(slug);
      if (inLatest) {
        targetTitles.set(slug, inLatest.title);
        continue;
      }
      for (const v of versions) {
        if (v.pages.has(slug)) {
          targetTitles.set(slug, v.pages.get(slug).title);
          break;
        }
      }
    }
    return { versions, latest, allSlugs: [...allSlugs].sort(), targetTitles };
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
}

/** Used by unit checks: write a docs page HTML file to dist. */
export function docsOutputPath(version, slug = '') {
  return version && version !== 'unversioned'
    ? path.join('docs', `v${version}`, ...(slug ? [slug] : []), 'index.html')
    : path.join('docs', ...(slug ? [slug] : []), 'index.html');
}

export { writeFile, escapeHtml };
