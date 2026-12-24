import { marked } from 'marked';
import hljs from 'highlight.js';
import { escapeHtml } from './common.mjs';

marked.use({
  gfm: true,
  breaks: false,
});

const LANGUAGE_ALIASES = {
  'c#': 'csharp',
  cs: 'csharp',
  sh: 'bash',
  shell: 'bash',
  console: 'bash',
  yml: 'yaml',
  toml: 'ini',
  env: 'ini',
  properties: 'ini',
  conf: 'ini',
  text: 'plaintext',
  txt: 'plaintext',
  html: 'xml',
  vue: 'xml',
  jsx: 'javascript',
  tsx: 'typescript',
  jsonc: 'json',
  rb: 'ruby',
  py: 'python',
  rs: 'rust',
  ex: 'elixir',
  exs: 'elixir',
  ps1: 'powershell',
  pwsh: 'powershell',
  md: 'markdown',
  dockerfile: 'dockerfile',
  postgresql: 'sql',
};

export function normalizeLanguage(language = '') {
  const lang = String(language).trim().toLowerCase();
  if (!lang) return '';
  return LANGUAGE_ALIASES[lang] || lang;
}

/** Highlight code to HTML, falling back to escaped plain text. */
export function highlightCode(code, language = '') {
  const lang = normalizeLanguage(language);
  const source = String(code ?? '').replace(/\n$/, '');
  if (lang && lang !== 'plaintext' && hljs.getLanguage(lang)) {
    try {
      return hljs.highlight(source, { language: lang, ignoreIllegals: true }).value;
    } catch {
      /* fall through to escaped plain text */
    }
  }
  return escapeHtml(source);
}

export function renderMarkdown(markdown) {
  return marked.parse(String(markdown ?? ''));
}

export function renderInline(markdown) {
  return marked.parseInline(String(markdown ?? ''));
}

/** Turn every <pre><code> inside a Cheerio document into a styled code block with a copy button. */
export function enhanceCodeBlocks($) {
  $('pre > code').each((_, el) => {
    const $code = $(el);
    const $pre = $code.parent();
    const raw = $code.text().replace(/\n$/, '');
    const classes = ($code.attr('class') || '').split(/\s+/);
    const langClass = classes.find((c) => c.startsWith('language-'));
    const lang = langClass ? langClass.slice('language-'.length) : '';
    $code.html(highlightCode(raw, lang));
    $code.removeAttr('class');
    const $block = $('<div class="codeblock"></div>');
    if (lang) $block.attr('data-lang', normalizeLanguage(lang));
    const $label = $('<span class="code-lang"></span>').text(normalizeLanguage(lang) || 'text');
    const $button = $(
      '<button class="copy-btn" type="button" aria-label="Copy code"><svg width="14" height="14" aria-hidden="true"><use href="#i-copy"/></svg><span data-copy-label>Copy</span></button>'
    ).attr('data-copy', raw);
    $pre.replaceWith($block);
    $block.append($label, $pre, $button);
    $pre.addClass('code-pre');
  });
  return $;
}

/** A single highlighted snippet for guide pages. */
export function renderSnippetBlock({ code, language = '', label = '' }) {
  const raw = String(code ?? '').replace(/\r\n/g, '\n').replace(/\n$/, '');
  const lang = normalizeLanguage(language);
  return `<div class="snippet" data-lang="${escapeHtml(lang)}">
  <div class="snippet-head">
    <span class="snippet-dots" aria-hidden="true"><i></i><i></i><i></i></span>
    <span class="snippet-label">${escapeHtml(label || lang || 'snippet')}</span>
    <button class="copy-btn copy-btn-light" type="button" data-copy="${escapeHtml(raw)}" aria-label="Copy code"><svg width="14" height="14" aria-hidden="true"><use href="#i-copy"/></svg><span data-copy-label>Copy</span></button>
  </div>
  <pre class="code-pre"><code class="hljs">${highlightCode(raw, lang)}</code></pre>
</div>`;
}
