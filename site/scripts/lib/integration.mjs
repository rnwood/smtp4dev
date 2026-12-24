import fs from 'node:fs';
import path from 'node:path';
import rawArticles from '../../src/data/integration/index.mjs';
import { GITHUB_URL, SITE_DIR } from './common.mjs';
import { normalizeLanguage } from './markdown.mjs';

const GROUPS = {
  web: {
    id: 'web',
    title: 'Web frameworks',
    kicker: 'Routes, controllers and test clients',
    description: 'Full HTTP frameworks whose integration tests send real email through the framework’s own mail layer.',
  },
  language: {
    id: 'language',
    title: 'Languages & test runners',
    kicker: 'Standard libraries and native test tools',
    description: 'Language-level mailers exercised with their native test runners — no web server required.',
  },
};

const LANG_BY_EXT = {
  '.cs': 'csharp',
  '.csproj': 'xml',
  '.js': 'javascript',
  '.mjs': 'javascript',
  '.ts': 'typescript',
  '.py': 'python',
  '.php': 'php',
  '.rb': 'ruby',
  '.java': 'java',
  '.go': 'go',
  '.rs': 'rust',
  '.ex': 'elixir',
  '.exs': 'elixir',
  '.json': 'json',
  '.yaml': 'yaml',
  '.yml': 'yaml',
  '.xml': 'xml',
  '.toml': 'ini',
  '.ini': 'ini',
  '.md': 'markdown',
};

function languageFor(file) {
  return normalizeLanguage(LANG_BY_EXT[path.extname(file).toLowerCase()] || 'plaintext');
}

function readFixture(fixtureDir, relPath, slug) {
  const full = path.join(fixtureDir, relPath);
  if (!fs.existsSync(full)) throw new Error(`Integration fixture ${slug}: missing file ${relPath}`);
  return fs.readFileSync(full, 'utf8').replace(/\r\n/g, '\n').replace(/\n$/, '');
}

function fileBlock(fixtureDir, relPath, slug) {
  return { path: relPath, language: languageFor(relPath), code: readFixture(fixtureDir, relPath, slug) };
}

function normalizeDoc(doc) {
  if (/^docs\//.test(doc.url) || doc.url.startsWith('/')) {
    const afterDocs = doc.url.replace(/^\/+docs\//, '').replace(/^docs\//, '');
    const [slugPart, hash] = afterDocs.split('#');
    // Resolved against the latest stable version when rendered, so clicking
    // an internal docs link never opens the version picker.
    return { ...doc, internal: true, docSlug: slugPart.replace(/^\/+|\/+$/g, ''), hash: hash ? `#${hash}` : '' };
  }
  return { ...doc, url: doc.url, internal: false };
}

export function loadIntegration(guidesData) {
  const errors = [];
  const seen = new Set();

  const articles = rawArticles.map((raw, index) => {
    const slug = raw.slug;
    const where = `Integration article ${slug || '(missing slug)'}`;
    if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(slug || '')) errors.push(`${where}: slug must be kebab-case`);
    if (seen.has(slug)) errors.push(`${where}: duplicate slug`);
    seen.add(slug);

    for (const field of ['name', 'displayName', 'cardText', 'group', 'guideSlug', 'testRunner', 'metaTitle', 'metaDescription', 'intro', 'cliSummary', 'apiSummary', 'verified']) {
      if (!raw[field]) errors.push(`${where}: missing ${field}`);
    }
    if (!GROUPS[raw.group]) errors.push(`${where}: unknown group ${raw.group}`);
    if (!guidesData.bySlug.has(raw.guideSlug)) errors.push(`${where}: guideSlug ${raw.guideSlug} does not exist`);
    if (raw.metaDescription && (raw.metaDescription.length < 110 || raw.metaDescription.length > 160)) {
      errors.push(`${where}: metaDescription length ${raw.metaDescription.length} outside 110–160`);
    }

    const fixtureDir = path.join(SITE_DIR, 'testing', 'frameworks', slug);
    if (!fs.existsSync(fixtureDir)) {
      errors.push(`${where}: missing fixture directory ${fixtureDir}`);
      return null;
    }

    let appFiles = [];
    let supportFiles = [];
    let cli = null;
    let api = null;
    try {
      appFiles = (raw.appFiles || []).map((p) => fileBlock(fixtureDir, p, slug));
      supportFiles = (raw.supportFiles || []).map((p) => fileBlock(fixtureDir, p, slug));
      cli = { ...fileBlock(fixtureDir, raw.cliFile, slug), summary: raw.cliSummary, notes: raw.cliNotes || [] };
      api = { ...fileBlock(fixtureDir, raw.apiFile, slug), summary: raw.apiSummary, notes: raw.apiNotes || [] };
    } catch (error) {
      errors.push(`${where}: ${error.message}`);
      return null;
    }

    if (!appFiles.length) errors.push(`${where}: no appFiles`);
    const testText = [cli.code, api.code, ...supportFiles.map((f) => f.code)].join('\n');
    if (!testText.includes('delivertostdout') || !testText.includes('exitafter')) {
      errors.push(`${where}: CLI test (or its support helper) must exercise --delivertostdout and --exitafter`);
    }
    if (!/api\/Messages/i.test(testText)) errors.push(`${where}: API test (or its support helper) must call /api/Messages`);
    if (!/api\/Messages\/\*/i.test(testText)) errors.push(`${where}: API test (or its support helper) must clear via /api/Messages/*`);

    const missingVerified = ['environment', 'command', 'result'].filter((k) => !raw.verified?.[k]);
    if (missingVerified.length) errors.push(`${where}: verified missing ${missingVerified.join(', ')}`);

    return {
      ...raw,
      index,
      fixtureDir,
      fixtureRel: `site/testing/frameworks/${slug}`,
      appFiles,
      supportFiles,
      cli,
      api,
      officialDocs: (raw.officialDocs || []).map(normalizeDoc),
      guide: guidesData.bySlug.get(raw.guideSlug),
      groupMeta: GROUPS[raw.group],
      workflowUrl: `${GITHUB_URL}/blob/master/.github/workflows/integration-articles.yml`,
      fixtureUrl: `${GITHUB_URL}/tree/master/site/testing/frameworks/${slug}`,
    };
  }).filter(Boolean);

  if (errors.length) {
    throw new Error(`Integration article validation failed:\n- ${errors.join('\n- ')}`);
  }

  const ordered = [...articles].sort((a, b) => a.index - b.index);
  ordered.forEach((article, i) => {
    article.prev = i > 0 ? ordered[i - 1] : null;
    article.next = i < ordered.length - 1 ? ordered[i + 1] : null;
  });

  const groups = Object.values(GROUPS).map((g) => ({
    ...g,
    articles: ordered.filter((a) => a.group === g.id),
  }));

  const byGuideSlug = new Map(ordered.map((a) => [a.guideSlug, a]));
  const bySlug = new Map(ordered.map((a) => [a.slug, a]));

  return { articles: ordered, groups, bySlug, byGuideSlug };
}
