import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';

export const SITE_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
export const REPO_ROOT = path.resolve(SITE_DIR, '..');
export const PUBLIC_DIR = path.join(SITE_DIR, 'public');
export const DIST_DIR = path.join(SITE_DIR, 'dist');
export const SRC_DIR = path.join(SITE_DIR, 'src');

function normalizeBase(value) {
  let base = String(value || '/').trim();
  if (!base.startsWith('/')) base = '/' + base;
  if (!base.endsWith('/')) base += '/';
  return base.replace(/\/{2,}/g, '/');
}

export const BASE_PATH = normalizeBase(process.env.BASE_PATH || '/');
export const SITE_ORIGIN = (process.env.SITE_ORIGIN || 'https://smtp4dev.github.io').replace(/\/+$/, '');
export const SITE_NAME = 'smtp4dev';
export const GITHUB_REPO = 'smtp4dev/smtp4dev.github.io';
export const GITHUB_URL = `https://github.com/${GITHUB_REPO}`;
export const RELEASES_URL = `${GITHUB_URL}/releases`;

/** Site-relative URL that respects the GitHub Pages project base path. */
export function href(p = '') {
  return BASE_PATH + String(p).replace(/^\/+/, '');
}

/** Absolute canonical URL. */
export function absUrl(p = '') {
  return SITE_ORIGIN + href(p);
}

export function escapeHtml(value = '') {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

const DATE_FMT = new Intl.DateTimeFormat('en-GB', {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
});

export function formatDate(value) {
  if (!value) return '';
  const d = /^\d{4}-\d{2}-\d{2}$/.test(value) ? new Date(value + 'T00:00:00Z') : new Date(value);
  return DATE_FMT.format(d);
}

export function compareSemver(a, b) {
  const pa = a.split('.').map(Number);
  const pb = b.split('.').map(Number);
  for (let i = 0; i < 3; i += 1) {
    if (pa[i] !== pb[i]) return pb[i] - pa[i];
  }
  return 0;
}

export function git(args, options = {}) {
  return execFileSync('git', args, {
    cwd: REPO_ROOT,
    encoding: options.encoding === undefined ? 'utf8' : options.encoding,
    maxBuffer: 128 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

export function gitText(args) {
  return String(git(args)).trim();
}

export function isStableTag(tag) {
  return /^\d+\.\d+\.\d+$/.test(tag);
}

/**
 * All stable releases, newest first. Each entry records whether the tag ships
 * a docs/ folder. Older releases without docs remain visible in the picker as
 * links to GitHub, but only tags with docs get versioned snapshots.
 */
export function getReleases() {
  const tags = gitText(['tag', '-l'])
    .split(/\r?\n/)
    .map((t) => t.trim())
    .filter((t) => isStableTag(t))
    .sort(compareSemver);

  return tags.map((tag) => {
    const docsFiles = gitText(['ls-tree', '-r', '--name-only', tag, '--', 'docs'])
      .split(/\r?\n/)
      .filter((f) => f.startsWith('docs/') && f.endsWith('.md'));
    const date = gitText(['log', '-1', '--format=%cs', tag]);
    return {
      tag,
      version: tag,
      date,
      hasDocs: docsFiles.length > 0,
      docCount: docsFiles.length,
    };
  });
}

export function getDocsReleases() {
  return getReleases().filter((r) => r.hasDocs);
}

export function writeFile(relOrAbs, content) {
  const file = path.isAbsolute(relOrAbs) ? relOrAbs : path.join(DIST_DIR, relOrAbs);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, content);
  return file;
}

export function copyDir(src, dest) {
  if (!fs.existsSync(src)) return;
  fs.mkdirSync(dest, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const from = path.join(src, entry.name);
    const to = path.join(dest, entry.name);
    if (entry.isDirectory()) copyDir(from, to);
    else fs.copyFileSync(from, to);
  }
}

export function kebab(input) {
  return String(input)
    .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
    .replace(/[_\s.]+/g, '-')
    .replace(/-+/g, '-')
    .replace(/^-|-$/g, '')
    .toLowerCase();
}

/** Slug for a docs file path relative to docs/, e.g. dev/README.md -> dev. */
export function docsSlugFromPath(relPath) {
  const clean = relPath.replaceAll('\\', '/').replace(/^docs\//, '');
  if (clean === 'README.md') return '';
  const parts = clean.replace(/\.md$/i, '').split('/');
  const last = parts.pop();
  const mapped = parts.map((p) => kebab(p));
  const isIndex = /^readme$/i.test(last);
  if (!isIndex) mapped.push(kebab(last));
  return mapped.filter(Boolean).join('/');
}

export function readingMinutes(text) {
  const words = String(text || '').trim().split(/\s+/).filter(Boolean).length;
  return Math.max(1, Math.round(words / 220));
}
