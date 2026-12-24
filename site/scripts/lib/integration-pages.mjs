import {
  GITHUB_URL,
  absUrl,
  escapeHtml,
  formatDate,
  href,
} from './common.mjs';
import { highlightCode, renderSnippetBlock } from './markdown.mjs';
import { versionedDocsUrl } from './docs.mjs';
import {
  breadcrumbLd,
  head,
  icon,
  renderSearchDialog,
  siteFooter,
  siteHeader,
} from './templates.mjs';

const INDEX_PATH = 'guides/integration-testing/';

function articlePath(article) {
  return `${INDEX_PATH}${article.slug}/`;
}

function renderCodeFile(file) {
  const copy = escapeHtml(file.code);
  return `<div class="code-file">
  <div class="cf-head">
    <span class="snippet-dots" aria-hidden="true"><i></i><i></i><i></i></span>
    <span class="cf-path">${escapeHtml(file.path)}</span>
    <span class="cf-lang">${escapeHtml(file.language)}</span>
    <button class="copy-btn copy-btn-light" type="button" data-copy="${copy}" aria-label="Copy ${escapeHtml(file.path)}"><svg width="14" height="14" aria-hidden="true"><use href="#i-copy"/></svg><span data-copy-label>Copy</span></button>
  </div>
  <pre class="code-pre"><code class="hljs">${highlightCode(file.code, file.language)}</code></pre>
</div>`;
}

function renderSourceCards(docs, latestVersion) {
  return docs
    .map((d) =>
      d.internal
        ? `<a class="source-card source-card-internal" href="${versionedDocsUrl(latestVersion, d.docSlug || '') + (d.hash || '')}">
        <span class="src-ico">${icon('book', 18)}</span>
        <span class="src-txt"><b>${escapeHtml(d.label)}</b><em>smtp4dev docs</em></span>
        ${icon('arrow', 15)}
      </a>`
        : `<a class="source-card" href="${escapeHtml(d.url)}" target="_blank" rel="noopener noreferrer">
        <span class="src-ico">${icon('book', 18)}</span>
        <span class="src-txt"><b>${escapeHtml(d.label)}</b><em>${escapeHtml(new URL(d.url).hostname.replace(/^www\./, ''))}</em></span>
        ${icon('external', 15)}
      </a>`
    )
    .join('\n');
}

function integrationCard(article) {
  return `<a class="it-card" href="${href(articlePath(article))}">
    <div class="itc-top"><span class="itc-runner">${escapeHtml(article.testRunner)}</span><span class="itc-check">${icon('check', 13)} Verified</span></div>
    <h3>${escapeHtml(article.displayName)}</h3>
    <p>${escapeHtml(article.cardText)}</p>
    <div class="itc-foot"><span class="itc-chip">CLI</span><span class="itc-chip">REST API</span><b>Read the tested guide ${icon('arrow', 14)}</b></div>
  </a>`;
}

/* ───────────────────────────── Index page ───────────────────────────── */

export function renderIntegrationIndex({ docs, guidesData, integration }) {
  const latest = docs.latest;
  const articles = integration.articles;
  const title = `Email integration testing guides — tested CLI and API options for ${articles.length} frameworks`;
  const description = `Tested integration testing articles for ${articles.length} frameworks with smtp4dev: start it from the CLI to capture raw messages or assert through the REST API.`;
  const jsonLd = [
    {
      '@context': 'https://schema.org',
      '@type': 'CollectionPage',
      name: 'smtp4dev integration testing guides',
      description,
      url: absUrl(INDEX_PATH),
      inLanguage: 'en',
      isPartOf: { '@type': 'WebSite', name: 'smtp4dev', url: absUrl('') },
      mainEntity: {
        '@type': 'ItemList',
        numberOfItems: articles.length,
        itemListElement: articles.map((a, i) => ({
          '@type': 'ListItem',
          position: i + 1,
          name: a.metaTitle,
          url: absUrl(articlePath(a)),
        })),
      },
    },
    breadcrumbLd([
      { name: 'Home', path: '' },
      { name: 'Guides', path: 'guides/' },
      { name: 'Integration testing', path: INDEX_PATH },
    ]),
  ];

  const groupsHtml = integration.groups
    .map((group, gi) => `<section class="it-group" id="${group.id}">
      <div class="gc-head">
        <div class="gc-head-num">${String(gi + 1).padStart(2, '0')}</div>
        <div><div class="gc-kicker">${escapeHtml(group.kicker)}</div><h2>${escapeHtml(group.title)}</h2><p>${escapeHtml(group.description)}</p></div>
        <span class="gc-count">${group.articles.length} tested guides</span>
      </div>
      <div class="it-cards">
        ${group.articles.map(integrationCard).join('\n')}
      </div>
    </section>`)
    .join('\n');

  const compareRows = [
    ['How smtp4dev starts', '<code>--delivertostdout="*" --exitafter=1</code> (exits after N captured messages)', 'Normal smtp4dev process with <code>--urls</code> and SMTP port'],
    ['How the test reads mail', 'Parses the raw MIME message between ASCII markers on stdout', 'Polls <code>GET /api/Messages?pageSize=50</code> and inspects <code>results</code>'],
    ['Reset between tests', 'Each test starts its own smtp4dev process', '<code>DELETE /api/Messages/*</code> before each test'],
    ['Extra assertions', 'Raw MIME source is already in hand (headers, body, MIME structure)', '<code>/raw</code>, <code>/plaintext</code>, <code>/source</code>, attachments and more via the API'],
    ['Ports used in these fixtures', 'SMTP 2525; web UI on an ephemeral port (<code>http://127.0.0.1:0</code>)', 'SMTP 2526; HTTP API/UI on <code>http://127.0.0.1:5001</code>'],
    ['Best for', 'Fast CI jobs, scripts, and environments where no web port should be opened', 'Debugging in the browser while tests run, richer message assertions, shared smtp4dev service'],
  ];

  return `${head({
    title,
    description,
    canonicalPath: INDEX_PATH,
    ogType: 'website',
    jsonLd,
    bodyClass: 'integration-index-page',
  })}
<div class="guides-view">
  ${siteHeader({ active: 'guides', latestVersion: latest.tag })}
  <main>
    <section class="guides-hero it-hero">
      <div class="wrap guides-hero-grid">
        <div>
          <div class="eyebrow">Integration testing · ${articles.length} tested articles</div>
          <h1>Integration-test any framework's email with <em>smtp4dev</em>.</h1>
          <p class="lede">For every common development framework we ship a working application, two executed integration tests, and the exact code that ran. Pick the CLI option to capture raw messages on stdout, or the REST API option to query, reset and inspect captured mail while your tests run.</p>
          <div class="guide-hero-meta"><span><b>${articles.length}</b> frameworks</span><span><b>${articles.length * 2}</b> executed tests</span><span>Verified against <b>smtp4dev v${escapeHtml(latest.tag)}</b></span></div>
        </div>
        <aside class="verified-card it-index-card" aria-label="How the articles are tested">
          <div class="vc-head"><span class="vc-dot"></span><span>How every article is tested</span><em>Real runs</em></div>
          <ul class="vc-list">
            <li>${icon('check', 15)}<span><b>A real app.</b> A route, controller or handler sends mail through the framework's own SMTP mailer.</span></li>
            <li>${icon('check', 15)}<span><b>CLI test.</b> smtp4dev runs with <code>--delivertostdout=* --exitafter=1</code>; the test parses the raw message from stdout.</span></li>
            <li>${icon('check', 15)}<span><b>API test.</b> smtp4dev exposes its REST API; the test clears mail, sends, polls and checks raw + plaintext bodies.</span></li>
            <li>${icon('check', 15)}<span><b>Executed in CI.</b> The fixture and its matrix workflow live in the repository, so drift breaks visibly.</span></li>
          </ul>
          <div class="vc-foot"><a href="${GITHUB_URL}/blob/master/.github/workflows/integration-articles.yml" target="_blank" rel="noopener noreferrer">View the CI workflow ↗</a><a href="${GITHUB_URL}/tree/master/site/testing/frameworks" target="_blank" rel="noopener noreferrer">Browse fixtures ↗</a></div>
        </aside>
      </div>
    </section>

    <section class="it-directory">
      <div class="wrap">
        ${groupsHtml}

        <section class="it-compare" id="compare">
          <div class="section-kicker"><span>Which option?</span><span>Identical assertions, different transport</span></div>
          <h2 class="display">CLI stdout or REST API: pick what fits your pipeline.</h2>
          <div class="table-wrap it-compare-table">
            <table>
              <thead><tr><th></th><th>Option A · CLI capture</th><th>Option B · REST API</th></tr></thead>
              <tbody>
                ${compareRows.map(([label, cli, api]) => `<tr><th scope="row">${label}</th><td>${cli}</td><td>${api}</td></tr>`).join('\n')}
              </tbody>
            </table>
          </div>
          <p class="it-compare-note">Every article shows both implementations in full. Mix them freely: a test suite can use the CLI option in CI and the API option when a developer wants to open <code>http://localhost:5000</code> and inspect the same message in the UI.</p>
        </section>

        <div class="directory-missing">
          <div><div class="section-kicker"><span>Using another framework?</span><span>It is still the same two options</span></div><h2 class="display">Any language can make the same two calls.</h2></div>
          <div><p>Start smtp4dev with <code>--delivertostdout="*" --exitafter=N --smtpport=2525 --db= --nousersettings</code> and parse the text between <code>--- BEGIN SMTP4DEV MESSAGE ---</code> and <code>--- END SMTP4DEV MESSAGE ---</code>. Or run smtp4dev normally and assert with <code>GET /api/Messages?pageSize=50</code>, <code>DELETE /api/Messages/*</code> and <code>GET /api/Messages/{id}/raw</code>.</p><p><a class="text-link" href="${versionedDocsUrl(latest.tag, 'testing')}">Read the smtp4dev testing guide ${icon('arrow', 14)}</a></p></div>
        </div>
      </div>
    </section>
  </main>
  ${siteFooter({ latestVersion: latest.tag })}
</div>
${renderSearchDialog()}
</body>
</html>`;
}

/* ───────────────────────────── Article page ───────────────────────────── */

export function renderIntegrationArticle({ docs, guidesData, integration, article }) {
  const latest = docs.latest;
  const title = article.metaTitle;
  const description = article.metaDescription;
  const canonicalPath = articlePath(article);
  const group = article.groupMeta;
  const toc = [
    { id: 'options', label: 'CLI vs API options', level: 2 },
    { id: 'app', label: 'App under test', level: 2 },
    { id: 'cli', label: 'Option A: CLI capture', level: 2 },
    { id: 'api', label: 'Option B: REST API', level: 2 },
    { id: 'notes', label: 'Things to know', level: 2 },
    { id: 'run', label: 'Run & verified result', level: 2 },
    { id: 'official-docs', label: 'Official documentation', level: 2 },
  ];

  const jsonLd = [
    {
      '@context': 'https://schema.org',
      '@type': 'TechArticle',
      headline: title,
      description,
      inLanguage: 'en',
      datePublished: article.verifiedDate,
      dateModified: article.verifiedDate,
      articleSection: 'Integration testing',
      keywords: [article.displayName, 'smtp4dev', 'integration testing', 'email testing', 'CLI', 'REST API'],
      url: absUrl(canonicalPath),
      mainEntityOfPage: { '@type': 'WebPage', '@id': absUrl(canonicalPath) },
      author: { '@type': 'Organization', name: 'smtp4dev contributors', url: absUrl('') },
      publisher: { '@type': 'Organization', name: 'smtp4dev', logo: { '@type': 'ImageObject', url: absUrl('assets/brand/logo.png') } },
      isPartOf: { '@type': 'WebSite', name: 'smtp4dev', url: absUrl('') },
      about: { '@type': 'Thing', name: article.displayName },
      mentions: { '@type': 'SoftwareApplication', name: 'smtp4dev', softwareVersion: latest.tag },
    },
    breadcrumbLd([
      { name: 'Home', path: '' },
      { name: 'Guides', path: 'guides/' },
      { name: 'Integration testing', path: INDEX_PATH },
      { name: article.displayName, path: canonicalPath },
    ]),
  ];

  const supportHtml = article.supportFiles.length
    ? `<details class="support-files">
      <summary>${icon('layers', 16)} <span><b>Support files (${article.supportFiles.length})</b> — test helpers, configuration and build files used by the code above</span>${icon('chev', 15)}</summary>
      <div class="support-body">${article.supportFiles.map(renderCodeFile).join('\n')}</div>
    </details>`
    : '';

  const notesHtml = article.notes?.length
    ? `<section class="it-section" id="notes">
      <div class="section-kicker"><span>Things to know</span><span>From building and running this fixture</span></div>
      <h2>Notes from the tested setup</h2>
      <div class="notes-card">${icon('info', 19)}<ul>${article.notes.map((n) => `<li>${escapeHtml(n)}</li>`).join('')}</ul></div>
    </section>`
    : '';

  const related = integration.articles
    .filter((a) => a.slug !== article.slug)
    .sort((a, b) => (a.group === article.group ? 0 : 1) - (b.group === article.group ? 0 : 1) || a.index - b.index)
    .slice(0, 3);

  const tocHtml = toc.map((t) => `<a class="toc-link level-${t.level}" href="#${t.id}">${escapeHtml(t.label)}</a>`).join('\n');

  return `${head({
    title,
    description,
    canonicalPath,
    ogType: 'article',
    jsonLd,
    bodyClass: 'integration-article-page',
    extraBodyAttrs: `data-integration-slug="${escapeHtml(article.slug)}"`,
  })}
<div class="guides-view">
  ${siteHeader({ active: 'guides', latestVersion: latest.tag })}
  <main>
    <article>
      <header class="guide-hero it-article-hero">
        <div class="wrap guides-hero-grid">
          <div class="guide-hero-copy">
            <nav class="crumbs" aria-label="Breadcrumb"><a href="${href('')}">Home</a><span>/</span><a href="${href('guides/')}">Guides</a><span>/</span><a href="${href(INDEX_PATH)}">Integration testing</a><span>/</span><span>${escapeHtml(article.name)}</span></nav>
            <div class="eyebrow">Tested integration guide · ${escapeHtml(group.title)}</div>
            <h1>${escapeHtml(article.metaTitle)}</h1>
            <p class="lede">${escapeHtml(article.intro)}</p>
            <div class="guide-byline">
              <span>${icon('check', 14)} Verified ${escapeHtml(formatDate(article.verifiedDate))}</span>
              <span>${icon('terminal', 14)} ${escapeHtml(article.testRunner)}</span>
              <span>${icon('clock', 14)} CLI + REST API options</span>
            </div>
          </div>
          <aside class="verified-card" aria-label="Verified test run summary">
            <div class="vc-head"><span class="vc-dot"></span><span>Verified test run</span><em>smtp4dev v${escapeHtml(latest.tag)}</em></div>
            <dl class="vc-rows">
              <div><dt>Environment</dt><dd>${escapeHtml(article.verified.environment)}</dd></div>
              <div><dt>Command</dt><dd><code>${escapeHtml(article.verified.command)}</code></dd></div>
              <div><dt>Result</dt><dd class="vc-result">${icon('check', 14)} ${escapeHtml(article.verified.result)}</dd></div>
            </dl>
            <div class="vc-foot"><a href="${article.workflowUrl}" target="_blank" rel="noopener noreferrer">CI workflow ↗</a><a href="${article.fixtureUrl}" target="_blank" rel="noopener noreferrer">Fixture source ↗</a></div>
          </aside>
        </div>
      </header>

      <div class="wrap it-shell">
        <div class="it-main">
          <section class="it-section" id="options">
            <div class="section-kicker"><span>Choose your option</span><span>Both are executed in CI for ${escapeHtml(article.name)}</span></div>
            <h2>Two ways to verify the message</h2>
            <p class="it-lead">The application code is identical for both options. Only the smtp4dev process and the assertion style change — and every test file below is complete, not a sketch.</p>
            <div class="it-option-grid">
              <article class="it-option it-option-cli">
                <div class="io-top"><span class="io-tag">Option A · CLI</span><span class="io-port">SMTP 2525 · stdout capture</span></div>
                <h3>Capture raw mail on stdout</h3>
                <p>Start smtp4dev with <code>--delivertostdout="*"</code> and <code>--exitafter=1</code>. It writes the raw RFC 822 message to stdout between two ASCII markers and exits with code 0 after the message is delivered.</p>
                <code class="io-cmd">smtp4dev --delivertostdout="*" --exitafter=1 --smtpport=2525 --imapport=0 --pop3port=0 --db= --nousersettings --urls=http://127.0.0.1:0</code>
                <ul><li>No HTTP API port needed.</li><li>You get the raw MIME bytes, including headers and encoded bodies.</li><li>Logs go to stderr; stdout contains only message blocks.</li></ul>
                <a href="#cli">Jump to the CLI test ${icon('arrow', 13)}</a>
              </article>
              <article class="it-option it-option-api">
                <div class="io-top"><span class="io-tag">Option B · REST API</span><span class="io-port">HTTP :5001 · SMTP :2526</span></div>
                <h3>Query, reset and inspect via API</h3>
                <p>Run smtp4dev normally, clear captured mail before each test, and poll the paginated message list until the expected subject appears. Then fetch exactly what you need.</p>
                <ul class="io-endpoints">
                  <li><code>GET /api/Messages?pageSize=50</code><span>List summaries in <code>results</code></span></li>
                  <li><code>DELETE /api/Messages/*</code><span>Clear every captured message</span></li>
                  <li><code>GET /api/Messages/{id}/raw</code><span>Raw MIME source</span></li>
                  <li><code>GET /api/Messages/{id}/plaintext</code><span>Decoded text body</span></li>
                </ul>
                <a href="#api">Jump to the API test ${icon('arrow', 13)}</a>
              </article>
            </div>
            <p class="it-port-note">${icon('info', 15)} <span>These fixtures deliberately use different ports for the two options — CLI on SMTP <code>2525</code>, API on SMTP <code>2526</code> and HTTP <code>5001</code> — so both test files can run at the same time without a race. Change the constants in the files if your CI already reserves those ports.</span></p>
          </section>

          <section class="it-section" id="app">
            <div class="section-kicker"><span>App under test</span><span>${article.appFiles.length} application file${article.appFiles.length === 1 ? '' : 's'}</span></div>
            <h2>The ${escapeHtml(article.name)} app being exercised</h2>
            <p class="it-lead">This is the smallest realistic slice of a ${escapeHtml(article.name)} app: an HTTP endpoint that accepts a name and recipient, sends a welcome email to <code>dev@example.com</code> addressed to the recipient, and returns <code>202 Accepted</code>.</p>
            ${article.appFiles.map(renderCodeFile).join('\n')}
            ${supportHtml}
          </section>

          <section class="it-section" id="cli">
            <div class="section-kicker"><span>Option A · CLI</span><span>Raw stdout capture · no API needed</span></div>
            <h2>Capture the welcome email from smtp4dev stdout</h2>
            <p class="it-lead">${escapeHtml(article.cli.summary)}</p>
            ${renderCodeFile(article.cli)}
            <div class="it-inline-note">${icon('info', 15)} <span><code>--exitafter=1</code> counts only messages actually written to stdout. The process exits with code 0 after a short flush delay; <code>--delivertostdout=*</code> matches every mailbox.</span></div>
          </section>

          <section class="it-section" id="api">
            <div class="section-kicker"><span>Option B · REST API</span><span>Paginated results · raw and plaintext endpoints</span></div>
            <h2>Assert the welcome email through the REST API</h2>
            <p class="it-lead">${escapeHtml(article.api.summary)}</p>
            ${renderCodeFile(article.api)}
            <div class="it-inline-note">${icon('info', 15)} <span>In smtp4dev 3.19.0, <code>GET /api/Messages</code> returns <code>{ "results": [...], "currentPage": 1, ... }</code>. Read <code>results</code>, not the top-level body, and clear with <code>DELETE /api/Messages/*</code> (a literal asterisk) — not <code>DELETE /api/Messages</code>.</span></div>
          </section>

          ${notesHtml}

          <section class="it-section" id="run">
            <div class="section-kicker"><span>Run it yourself</span><span>Verified ${escapeHtml(formatDate(article.verifiedDate))}</span></div>
            <h2>Run the tests and check the result</h2>
            ${article.setupCode ? `<div class="it-setup">${renderSnippetBlock({ code: article.setupCode, language: 'bash', label: 'Setup' })}</div>` : ''}
            <div class="it-result-card">
              <div class="irc-head"><span class="vc-dot"></span><span>Actual test run</span><em>${escapeHtml(formatDate(article.verifiedDate))}</em></div>
              <dl>
                <div><dt>Environment</dt><dd>${escapeHtml(article.verified.environment)}</dd></div>
                <div><dt>Command</dt><dd><code>${escapeHtml(article.verified.command)}</code></dd></div>
                <div><dt>Result</dt><dd class="vc-result">${icon('check', 15)} ${escapeHtml(article.verified.result)}</dd></div>
                <div><dt>smtp4dev</dt><dd><code>v${escapeHtml(latest.tag)}</code> (Linux x64 in CI, Windows x64 locally) · <code>--delivertostdout</code> for CLI, HTTP API enabled for API</dd></div>
              </dl>
              <div class="irc-proof">The same fixture runs in the repository's <a href="${article.workflowUrl}" target="_blank" rel="noopener noreferrer">integration-articles workflow</a> on every pull request that touches it. Browse the exact files under <a href="${article.fixtureUrl}" target="_blank" rel="noopener noreferrer">${escapeHtml(article.fixtureRel)}</a>.</div>
            </div>
          </section>

          <section class="it-section" id="official-docs">
            <div class="section-kicker"><span>Go to the source</span><span>Official documentation</span></div>
            <h2>Official documentation</h2>
            <p class="it-lead">Framework testing docs for the APIs used above, plus smtp4dev's own guide to automated tests and the stdout capture contract.</p>
            <div class="source-list">${renderSourceCards(article.officialDocs, latest.tag)}</div>
            <p class="it-crosslink">Configuring ${escapeHtml(article.name)} for smtp4dev for the first time? Start with the <a href="${href(`guides/${article.guideSlug}/`)}">${escapeHtml(article.name)} SMTP setup guide ${icon('arrow', 13)}</a>.</p>
          </section>

          <nav class="guide-pager" aria-label="More integration testing articles">
            ${article.prev ? `<a class="pager-prev" href="${href(articlePath(article.prev))}"><span>← Previous tested guide</span><b>${escapeHtml(article.prev.displayName)}</b></a>` : `<a class="pager-prev" href="${href(INDEX_PATH)}"><span>← All integration guides</span><b>Browse the directory</b></a>`}
            ${article.next ? `<a class="pager-next" href="${href(articlePath(article.next))}"><span>Next tested guide →</span><b>${escapeHtml(article.next.displayName)}</b></a>` : `<a class="pager-next" href="${href(INDEX_PATH)}"><span>All integration guides →</span><b>Back to the directory</b></a>`}
          </nav>
        </div>

        <aside class="guide-aside" aria-label="On this page and related integration guides">
          <div class="aside-sticky">
            <div class="toc-label">On this page</div>
            <div class="toc-links">${tocHtml}</div>
            <div class="aside-card">
              <div class="ac-kicker">More tested integration guides</div>
              <ul class="aside-links">
                ${related.map((a) => `<li><a href="${href(articlePath(a))}">${escapeHtml(a.displayName)} ${icon('arrow', 12)}</a></li>`).join('')}
              </ul>
              <a class="aside-all" href="${href(INDEX_PATH)}">All ${integration.articles.length} tested guides ${icon('arrow', 12)}</a>
            </div>
            <div class="aside-card aside-card-dark">
              <div class="ac-kicker light">Fixture status</div>
              <b>Verified against smtp4dev v${escapeHtml(latest.tag)}.</b>
              <p class="aside-p">CLI and API tests both passed on ${escapeHtml(formatDate(article.verifiedDate))}. Re-run them in CI or locally from <code>${escapeHtml(article.fixtureRel)}</code>.</p>
              <a href="${article.workflowUrl}" target="_blank" rel="noopener noreferrer">Open CI workflow ${icon('arrow', 13)}</a>
            </div>
          </div>
        </aside>
      </div>
    </article>

    <section class="related-guides">
      <div class="wrap">
        <div class="section-kicker"><span>Keep testing</span><span>${integration.articles.length} tested integration guides</span></div>
        <div class="related-head"><h2 class="display">Now test the same flow in another stack.</h2><a class="btn btn-ghost" href="${href(INDEX_PATH)}">All integration guides ${icon('arrow', 15)}</a></div>
        <div class="it-cards it-cards-related">${related.map(integrationCard).join('\n')}</div>
      </div>
    </section>
  </main>
  ${siteFooter({ latestVersion: latest.tag })}
</div>
${renderSearchDialog()}
</body>
</html>`;
}

/* ───────────────────────────── Promo on /guides/ ───────────────────────────── */

export function renderIntegrationPromo(integration) {
  const highlighted = ['aspnet-core', 'express', 'django', 'laravel', 'spring-boot', 'go', 'rust', 'phoenix']
    .map((slug) => integration.bySlug.get(slug))
    .filter(Boolean);
  return `<section class="integration-promo" aria-label="Integration testing guides">
  <div class="wrap integration-promo-grid">
    <div>
      <div class="section-kicker"><span>New · Tested integration testing articles</span><span>${integration.articles.length} frameworks · CLI + API</span></div>
      <h2 class="display">Integration-test the email flow, not just the mailer.</h2>
      <p>Every framework now has a dedicated integration-testing article with two executed tests: capture the raw message from the smtp4dev CLI on stdout, or assert it through the REST API. The exact code that passed in CI is shown on each page.</p>
      <div class="ip-actions"><a class="btn btn-primary" href="${href(INDEX_PATH)}">Browse integration testing guides ${icon('arrow', 15)}</a><a class="text-link" href="${href(INDEX_PATH)}#compare">Compare CLI vs API ${icon('arrow', 14)}</a></div>
    </div>
    <div class="ip-card">
      <div class="ipc-head"><span class="vc-dot"></span><span>Tested against smtp4dev v${escapeHtml('3.19.0')}</span><em>${integration.articles.length} fixtures</em></div>
      <div class="ipc-chips">
        ${highlighted.map((a) => `<a href="${href(articlePath(a))}">${escapeHtml(a.name)} ${icon('arrow', 12)}</a>`).join('\n')}
      </div>
      <div class="ipc-foot">${icon('check', 14)} <span>${integration.articles.length * 2} tests executed in CI · CLI stdout capture + REST API assertions</span></div>
    </div>
  </div>
</section>`;
}
