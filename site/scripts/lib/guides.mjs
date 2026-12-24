import { GUIDE_CATEGORIES } from '../../src/data/categories.mjs';
import frameworks from '../../src/data/guides/frameworks.mjs';
import cms from '../../src/data/guides/cms.mjs';
import ecommerce from '../../src/data/guides/ecommerce.mjs';
import collaboration from '../../src/data/guides/collaboration.mjs';
import devops from '../../src/data/guides/devops.mjs';
import automation from '../../src/data/guides/automation.mjs';
import tools from '../../src/data/guides/tools.mjs';
import { docsSlugFromPath, href } from './common.mjs';

const SOURCES = [
  ['languages-frameworks', frameworks],
  ['cms-publishing', cms],
  ['ecommerce-ops', ecommerce],
  ['collaboration', collaboration],
  ['devops-monitoring', devops],
  ['automation-apps', automation],
  ['tools-testing', tools],
];

/** smtp4dev docs links should stay on this site (and trigger the version picker). */
function normalizeOfficialDoc(doc) {
  let url = String(doc.url || '').trim();
  const ghDocs = url.match(/^https?:\/\/github\.com\/(?:rnwood\/smtp4dev|smtp4dev\/smtp4dev\.github\.io)\/(?:blob|tree)\/master\/docs(?:\/([^#?]+))?(?:#(.+))?$/i);
  if (ghDocs) {
    const file = ghDocs[1] || '';
    const hash = ghDocs[2] ? `#${ghDocs[2]}` : '';
    // Store the docs slug; pages resolve it against the latest stable version
    // so internal links never open the unversioned-link version picker.
    if (!file) return { ...doc, internal: true, docSlug: '', hash: '' };
    return { ...doc, internal: true, docSlug: docsSlugFromPath(file), hash };
  }
  return { ...doc, url, internal: false };
}

function stripInlineCode(text) {
  return String(text || '').replace(/`[^`]*`/g, '');
}

function validateGuide(guide, errors) {
  const where = `Guide ${guide.slug || '(missing slug)'}`;
  const required = ['slug', 'name', 'short', 'metaTitle', 'metaDescription', 'intro', 'snippet', 'steps', 'officialDocs'];
  for (const field of required) {
    if (!guide[field]) errors.push(`${where}: missing ${field}`);
  }
  if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(guide.slug || '')) errors.push(`${where}: slug must be kebab-case`);
  if (!guide.snippet?.code || !String(guide.snippet.code).trim()) errors.push(`${where}: snippet.code is empty`);
  if (!Array.isArray(guide.steps) || guide.steps.length < 2) errors.push(`${where}: needs at least 2 steps`);
  for (const [i, step] of (guide.steps || []).entries()) {
    if (!step.title || !step.text) errors.push(`${where}: step ${i + 1} needs title and text`);
  }
  if (!Array.isArray(guide.officialDocs) || !guide.officialDocs.length) errors.push(`${where}: needs at least one officialDocs link`);
  for (const d of guide.officialDocs || []) {
    if (!d.internal && !/^https?:\/\//.test(d.url || '')) errors.push(`${where}: bad officialDocs URL ${JSON.stringify(d.url)}`);
    if (!d.label) errors.push(`${where}: officialDocs link needs a label`);
  }
  const prose = [guide.intro, ...(guide.steps || []).map((s) => s.text), ...(guide.notes || []), guide.caveat || ''];
  for (const text of prose) {
    if (/<[a-zA-Z/]/.test(stripInlineCode(text))) {
      errors.push(`${where}: raw HTML-like "<" outside inline code (escape or wrap in backticks): ${String(text).slice(0, 100)}`);
    }
  }
  if (guide.metaDescription && (guide.metaDescription.length > 160 || guide.metaDescription.length < 110)) {
    errors.push(`${where}: metaDescription length ${guide.metaDescription.length} outside 110–160`);
  }
}

export function loadGuides() {
  const categories = GUIDE_CATEGORIES.map((c) => ({ ...c }));
  const categoryById = new Map(categories.map((c) => [c.id, c]));
  const guides = [];
  const errors = [];
  const seen = new Set();

  for (const [categoryId, list] of SOURCES) {
    const category = categoryById.get(categoryId);
    if (!category) throw new Error(`Unknown guide category ${categoryId}`);
    for (const raw of list) {
      const guide = { ...raw, category: categoryId, categoryName: category.name };
      guide.h1 = guide.h1 || guide.metaTitle || `Test emails from ${guide.name} with smtp4dev`;
      guide.officialDocs = (guide.officialDocs || []).map(normalizeOfficialDoc);
      validateGuide(guide, errors);
      if (seen.has(guide.slug)) errors.push(`Duplicate guide slug: ${guide.slug}`);
      seen.add(guide.slug);
      guides.push(guide);
    }
  }

  if (errors.length) {
    throw new Error(`Guide data validation failed:\n- ${errors.join('\n- ')}`);
  }

  const byCategory = new Map(categories.map((c) => [c.id, []]));
  for (const g of guides) byCategory.get(g.category).push(g);
  // Drop categories that have no guides (keeps the directory honest).
  const activeCategories = categories.filter((c) => byCategory.get(c.id).length > 0);
  const bySlug = new Map(guides.map((g) => [g.slug, g]));

  return { guides, categories: activeCategories, categoryById, byCategory, bySlug };
}
