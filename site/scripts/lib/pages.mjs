import {
  GITHUB_URL,
  RELEASES_URL,
  absUrl,
  escapeHtml,
  formatDate,
  href,
  readingMinutes,
} from './common.mjs';
import { versionedDocsUrl } from './docs.mjs';
import { renderIntegrationPromo } from './integration-pages.mjs';
import { renderMarkdown, renderSnippetBlock } from './markdown.mjs';
import {
  STAR_COUNT,
  breadcrumbLd,
  head,
  icon,
  organisationLd,
  renderSearchDialog,
  siteFooter,
  siteHeader,
  softwareApplicationLd,
  websiteLd,
} from './templates.mjs';

const HOME_TITLE = 'smtp4dev — the fake SMTP server for development and testing';
const HOME_DESCRIPTION =
  'smtp4dev is a free, open-source fake SMTP server for development and testing. Catch, inspect and test emails on localhost without spamming real customers.';

const HOME_FAQS = [
  {
    q: 'What is smtp4dev?',
    a: 'smtp4dev is a fake SMTP server for development and testing. Your application sends email to localhost as normal, smtp4dev accepts every message, and you inspect it in a web UI or terminal UI instead of delivering it to real recipients.',
  },
  {
    q: 'Does smtp4dev actually send email?',
    a: 'No. By default smtp4dev only captures messages locally. You can explicitly configure relay rules if you want selected messages forwarded to a real SMTP server, but nothing leaves your machine unless you set that up.',
  },
  {
    q: 'Is smtp4dev free?',
    a: 'Yes. smtp4dev is open source under the BSD-3-Clause licence, with no account or paid tier. You can install it with winget, Docker, the .NET global tool, or a standalone download from GitHub Releases.',
  },
  {
    q: 'Can I use smtp4dev with Docker?',
    a: 'Yes. Run rnwood/smtp4dev and publish port 80 for the web UI and port 25 for SMTP (for example -p 5000:80 -p 2525:25). Applications in other containers should connect with the smtp4dev service name rather than localhost.',
  },
  {
    q: 'Which protocols and features does smtp4dev support?',
    a: 'smtp4dev includes SMTP with optional TLS/STARTTLS and authentication, IMAP and POP3 access, a REST API with OpenAPI docs, a full TUI, multiple mailboxes and routing rules, relay, compose and reply, HTML compatibility reports and a viewport switcher.',
  },
  {
    q: 'Why does the docs site ask me to choose a version?',
    a: 'Documentation changes between releases. When you follow a link that does not name a version, the site asks which smtp4dev release you are using and then opens that release’s documentation snapshot.',
  },
];

function topPickGuides(guidesData, limit = 6) {
  const wanted = ['nodejs-nodemailer', 'laravel', 'django', 'wordpress', 'spring-boot-mail', 'docker-compose'];
  const picked = [];
  for (const slug of wanted) {
    const g = guidesData.bySlug.get(slug);
    if (g) picked.push(g);
  }
  for (const g of guidesData.guides) {
    if (picked.length >= limit) break;
    if (!picked.includes(g)) picked.push(g);
  }
  return picked.slice(0, limit);
}

export function renderHome({ docs, guidesData, integration }) {
  const latest = docs.latest;
  const topGuides = topPickGuides(guidesData);
  const guideCount = guidesData.guides.length;
  const faqLd = {
    '@context': 'https://schema.org',
    '@type': 'FAQPage',
    mainEntity: HOME_FAQS.map((f) => ({
      '@type': 'Question',
      name: f.q,
      acceptedAnswer: { '@type': 'Answer', text: f.a },
    })),
  };
  const jsonLd = [organisationLd(), websiteLd(latest.tag), softwareApplicationLd(latest.tag), faqLd];

  const guideCards = topGuides
    .map(
      (g) => `<a class="mini-guide" href="${href(`guides/${g.slug}/`)}">
        <span class="mg-cat">${escapeHtml(g.categoryName)}</span>
        <b>${escapeHtml(g.h1)}</b>
        <span class="mg-more">Read guide ${icon('arrow', 14)}</span>
      </a>`
    )
    .join('\n');

  const tag = latest.tag;
  const asset = (name) => `${RELEASES_URL}/download/${tag}/${name}`;
  const assets = {
    winX64: `Rnwood.Smtp4dev-win-x64-${tag}.zip`,
    winArm64: `Rnwood.Smtp4dev-win-arm64-${tag}.zip`,
    desktop: `Rnwood.Smtp4dev.Desktop-win-x64-${tag}.zip`,
    linuxX64: `Rnwood.Smtp4dev-linux-x64-${tag}.zip`,
    linuxArm64: `Rnwood.Smtp4dev-linux-arm64-${tag}.zip`,
    linuxArm: `Rnwood.Smtp4dev-linux-arm-${tag}.zip`,
    linuxMusl: `Rnwood.Smtp4dev-linux-musl-x64-${tag}.zip`,
    noRuntime: `Rnwood.Smtp4dev-noruntime-${tag}.zip`,
  };

  const faqHtml = HOME_FAQS.map(
    (f) => `<details class="faq-item">
        <summary>${escapeHtml(f.q)}<span class="faq-plus" aria-hidden="true"></span></summary>
        <p>${escapeHtml(f.a)}</p>
      </details>`
  ).join('\n');

  return `${head({
    title: HOME_TITLE,
    description: HOME_DESCRIPTION,
    canonicalPath: '',
    ogType: 'website',
    jsonLd,
    bodyClass: 'home-page',
  })}
<div class="home-view">
  ${siteHeader({ active: '', latestVersion: latest.tag })}

  <main>
    <section class="hero">
      <div class="wrap hero-grid">
        <div class="hero-copy">
          <div class="eyebrow">Fake SMTP · Real confidence · Since 2009</div>
          <h1>Catch every email <em>before</em> it reaches anyone.</h1>
          <p class="lede">smtp4dev is the fake SMTP server for development and testing. Point your app at localhost, watch every message land in a beautiful inspector, and never spam a real customer again.</p>
          <div class="cta-row">
            <a class="btn btn-primary" href="${versionedDocsUrl(latest.tag, '')}">Get started ${icon('arrow', 16)}</a>
            <a class="text-link" href="${versionedDocsUrl(latest.tag, '')}">Browse the docs ${icon('arrow', 15)}</a>
          </div>
          <div class="install-row">
            <div class="install-cmd"><span class="prompt">$</span><span>winget install smtp4dev</span></div>
            <button class="copy-btn" type="button" data-copy="winget install smtp4dev" aria-label="Copy install command">${icon('copy', 15)}<span data-copy-label>Copy</span></button>
          </div>
          <div class="platforms"><a href="#install-windows">Windows</a><a href="#install-macos">macOS</a><a href="#install-linux">Linux</a><a href="#install-docker">Docker</a><a href="#install-dotnet">.NET tool</a><a href="#install-downloads">Direct downloads</a></div>
          <div class="facts">
            <div class="fact"><b>${STAR_COUNT}</b><span>GitHub stars</span></div>
            <div class="fact"><b>${escapeHtml(latest.tag)}</b><span>Current release</span></div>
            <div class="fact"><b>BSD-3</b><span>Open source</span></div>
          </div>
        </div>
        <div class="hero-art">
          <div class="postcard">
            <div class="postcard-top"><span>Fig. 1 <b>◆</b> The message inspector</span><span>Local post · no real delivery</span></div>
            <div class="postcard-frame"><img src="${href('assets/screenshots/message-detail-view.png')}" width="1280" height="720" alt="smtp4dev message inspector showing a rendered HTML test email"></div>
            <div class="postcard-foot"><span>HTML view · compatibility report · raw source</span><span>smtp4dev / 03</span></div>
          </div>
          <svg class="postmark" viewBox="0 0 160 160" aria-hidden="true">
            <defs><path id="pmArcHome" d="M80,80 m-56,0 a56,56 0 1,1 112,0 a56,56 0 1,1 -112,0"/></defs>
            <circle cx="80" cy="80" r="69" fill="none" stroke="currentColor" stroke-width="2.2"/>
            <circle cx="80" cy="80" r="64" fill="none" stroke="currentColor" stroke-width=".8"/>
            <circle cx="80" cy="80" r="33" fill="none" stroke="currentColor" stroke-width="1.4"/>
            <text font-size="10.2" letter-spacing="1.9"><textPath href="#pmArcHome" startOffset="3%">DEVELOPMENT · NO REAL MAIL · TESTED ·</textPath></text>
            <path d="M60 74h40M60 82h40M60 90h26" stroke="currentColor" stroke-width="2.2" fill="none"/>
          </svg>
          <div class="ticket">
            ${icon('mail', 24)}
            <div><small>Delivered to</small><strong>localhost:2525</strong></div>
          </div>
          <div class="art-note">No customers were spammed<br>in the making of this screenshot.</div>
        </div>
      </div>
    </section>

    <section class="proof-strip" aria-label="Highlights">
      <div class="wrap proof-grid">
        <div class="proof"><span class="n">01</span><div><h3>Inspect everything</h3><p>HTML rendering, raw source, headers, MIME parts and viewport testing.</p></div></div>
        <div class="proof"><span class="n">02</span><div><h3>Speak every protocol</h3><p>SMTP, IMAP, POP3, a Swagger API and a full-featured terminal UI.</p></div></div>
        <div class="proof"><span class="n">03</span><div><h3>Test the hard parts</h3><p>HTML compatibility reports, validation, TLS, auth, rules and relay.</p></div></div>
        <div class="proof"><span class="n">04</span><div><h3>Runs where you do</h3><p>Windows, Linux, macOS, Docker or as a .NET global tool.</p></div></div>
      </div>
    </section>

    <section class="section" id="features">
      <div class="wrap">
        <div class="section-kicker"><span>Inside the envelope</span><span>Features · 01–06</span></div>
        <div class="feature-intro">
          <h2 class="display">Everything between “send” and “delivered”.</h2>
          <p>smtp4dev doesn't just swallow your test mail. It gives you a proper desk to open it, poke at it, and prove it will survive real inboxes — all without a single message leaving your machine.</p>
        </div>
        <div class="feature-grid">
          <div class="feature"><div class="num">No. 01</div><h3>HTML, properly rendered</h3><p>Switch viewports to simulate phones and tablets, inspect raw source, check headers and open every multipart MIME section.</p></div>
          <div class="feature"><div class="num">No. 02</div><h3>Compatibility reports</h3><p>See which CSS and HTML features are supported across Gmail, Outlook, Apple Mail and more, alongside HTML validation.</p></div>
          <div class="feature"><div class="num">No. 03</div><h3>Session transcripts</h3><p>Read every SMTP command and response, line by line, when delivery doesn't go to plan.</p></div>
          <div class="feature"><div class="num">No. 04</div><h3>Rule-based mailboxes</h3><p>Route incoming mail into mailboxes, relay to real servers, or auto-reply with scripts and error simulations.</p></div>
          <div class="feature"><div class="num">No. 05</div><h3>API &amp; OpenAPI</h3><p>Drive messages, sessions and mailboxes from your test suite with the REST API and Swagger docs at <code>/api</code>.</p></div>
          <div class="feature"><div class="num">No. 06</div><h3>Terminal UI mode</h3><p>Full functionality for servers and CI, with TLS/STARTTLS, authentication and auto-generated certificates.</p></div>
        </div>
      </div>
    </section>

    <section class="shots-section" id="screenshots">
      <div class="wrap">
        <div class="section-kicker"><span>Out of the envelope</span><span>Actual smtp4dev UI · 1280 × 720</span></div>
        <div class="feature-intro">
          <h2 class="display">A good look at every message.</h2>
          <p>Real screenshots of the app you get on localhost:5000. Inspect the rendered HTML, compare client support, jump into raw source, then switch to dark mode when the sun goes down.</p>
        </div>
        <div class="shots-grid">
          <figure class="shot-card shot-wide">
            <div class="shot-bar"><span class="shot-dots"><i></i><i></i><i></i></span><span class="shot-url">localhost:5000 — message inspector</span><span class="shot-tag">View</span></div>
            <div class="shot-img"><img src="${href('assets/screenshots/message-detail-view.png')}" width="1280" height="720" alt="smtp4dev message inspector with rendered HTML, MIME parts and analysis tabs"></div>
            <figcaption><span class="shot-no">Fig. 01</span><div><b>The message inspector</b><p>Rendered HTML, headers, raw source and MIME parts in one place, with a viewport switcher for responsive email checks.</p></div></figcaption>
          </figure>
          <figure class="shot-card">
            <div class="shot-bar"><span class="shot-dots"><i></i><i></i><i></i></span><span class="shot-url">localhost:5000 — analysis</span><span class="shot-tag">Check</span></div>
            <div class="shot-img"><img src="${href('assets/screenshots/html-analysis-view.png')}" width="1280" height="720" alt="smtp4dev HTML compatibility analysis showing CSS support across email clients"></div>
            <figcaption><span class="shot-no">Fig. 02</span><div><b>Compatibility analysis</b><p>See which HTML and CSS features popular email clients support before you hit send.</p></div></figcaption>
          </figure>
          <figure class="shot-card">
            <div class="shot-bar"><span class="shot-dots"><i></i><i></i><i></i></span><span class="shot-url">localhost:5000 — dark mode</span><span class="shot-tag">Dark</span></div>
            <div class="shot-img"><img src="${href('assets/screenshots/dark-mode-interface.png')}" width="1280" height="720" alt="smtp4dev dark mode showing SMTP session list and raw session log"></div>
            <figcaption><span class="shot-no">Fig. 03</span><div><b>Dark mode &amp; session logs</b><p>Follow every SMTP command and response when a message goes sideways.</p></div></figcaption>
          </figure>
        </div>
      </div>
    </section>

    <section class="guides-teaser" id="guides">
      <div class="wrap">
        <div class="section-kicker"><span>Field notes</span><span>${guideCount} practical guides</span></div>
        <div class="feature-intro">
          <h2 class="display">Using something that sends email? There's a guide for that.</h2>
          <p>Specific, verified SMTP settings and snippets for the frameworks, apps and tools you already use — from Nodemailer and Laravel to WordPress, Jenkins, GitLab and GitHub Actions.</p>
        </div>
        <div class="mini-guides">
          ${guideCards}
        </div>
        <div class="teaser-cta"><a class="btn btn-ghost" href="${href('guides/')}">Browse all ${guideCount} email testing guides ${icon('arrow', 15)}</a>${integration ? `<a class="btn btn-ghost" href="${href('guides/integration-testing/')}">${integration.articles.length} tested integration testing guides ${icon('arrow', 15)}</a>` : ''}</div>
      </div>
    </section>

    <section class="faq-section" id="faq">
      <div class="wrap">
        <div class="section-kicker"><span>Good questions</span><span>About smtp4dev</span></div>
        <div class="faq-layout">
          <div><h2 class="display">Before you send your first test email.</h2><p class="faq-lede">New to local mail capture? These are the questions developers ask most. Still stuck? The <a href="${versionedDocsUrl(latest.tag, 'getting-started')}">Getting Started guide</a> walks through install to first captured message.</p></div>
          <div class="faq-list">${faqHtml}</div>
        </div>
      </div>
    </section>

    <section class="install-band" id="install">
      <div class="wrap">
        <div class="install-head">
          <div><div class="section-kicker light"><span>Pick your vessel</span><span>v${escapeHtml(tag)} · BSD-3-Clause</span></div><h2 class="display">Install smtp4dev on your platform.</h2></div>
          <p>Every route below installs the same local SMTP server. Package-manager commands are copyable, and direct download links point at the v${escapeHtml(tag)} assets on GitHub Releases.</p>
        </div>
        <div class="platform-grid">
          <article class="platform-card" id="install-windows">
            <div class="pc-head"><span class="pc-os">Windows 10 / 11</span><span class="pc-method">winget</span></div>
            <h3>Install with winget</h3>
            <div class="mini-code"><code><span>$</span> winget install smtp4dev</code><button class="copy-btn" type="button" data-copy="winget install smtp4dev" aria-label="Copy winget command">${icon('copy', 14)}<span data-copy-label>Copy</span></button></div>
            <p class="pc-note">Then run <code>smtp4dev</code>. This installs the console server; the desktop GUI is a separate download below.</p>
            <div class="pc-links"><span>Direct downloads · v${escapeHtml(tag)}</span>
              <a href="${asset(assets.winX64)}">Windows x64 <em>.zip</em></a>
              <a href="${asset(assets.winArm64)}">Windows ARM64 <em>.zip</em></a>
              <a href="${asset(assets.desktop)}">Desktop app (GUI, x64) <em>.zip</em></a>
            </div>
          </article>

          <article class="platform-card" id="install-macos">
            <span id="install-dotnet" class="anchor-target" aria-hidden="true"></span>
            <div class="pc-head"><span class="pc-os">macOS · any OS with .NET 10</span><span class="pc-method">.NET tool</span></div>
            <h3>macOS: run as a .NET global tool</h3>
            <div class="mini-code"><code><span>$</span> dotnet tool install -g Rnwood.Smtp4dev</code><button class="copy-btn" type="button" data-copy="dotnet tool install -g Rnwood.Smtp4dev" aria-label="Copy dotnet tool command">${icon('copy', 14)}<span data-copy-label>Copy</span></button></div>
            <p class="pc-note">Requires the <a href="https://dotnet.microsoft.com/download/dotnet/10.0" target="_blank" rel="noopener noreferrer">.NET 10 SDK</a>. Start with <code>smtp4dev --smtpport=2525</code>.</p>
            <div class="pc-links"><span>Direct downloads &amp; links</span>
              <a href="${asset(assets.noRuntime)}">macOS / any OS no-runtime build <em>.zip</em></a>
              <a href="https://dotnet.microsoft.com/download/dotnet/10.0" target="_blank" rel="noopener noreferrer">Download .NET 10 SDK <em>↗</em></a>
              <a href="https://www.nuget.org/packages/Rnwood.Smtp4dev" target="_blank" rel="noopener noreferrer">Rnwood.Smtp4dev on NuGet <em>↗</em></a>
            </div>
          </article>

          <article class="platform-card" id="install-linux">
            <div class="pc-head"><span class="pc-os">Linux x64 · ARM64 · ARM · musl</span><span class="pc-method">direct</span></div>
            <h3>Download a standalone build</h3>
            <p class="pc-command"><span>$</span> unzip build.zip &amp;&amp; chmod +x smtp4dev &amp;&amp; ./smtp4dev</p>
            <p class="pc-note">Self-contained builds — no .NET runtime needed. For Alpine and other musl distros use the musl build.</p>
            <div class="pc-links"><span>Direct downloads · v${escapeHtml(tag)}</span>
              <a href="${asset(assets.linuxX64)}">Linux x64 (glibc) <em>.zip</em></a>
              <a href="${asset(assets.linuxArm64)}">Linux ARM64 <em>.zip</em></a>
              <a href="${asset(assets.linuxArm)}">Linux ARM 32-bit <em>.zip</em></a>
              <a href="${asset(assets.linuxMusl)}">Linux x64 (musl / Alpine) <em>.zip</em></a>
            </div>
          </article>

          <article class="platform-card" id="install-docker">
            <div class="pc-head"><span class="pc-os">Linux &amp; Windows containers</span><span class="pc-method">Docker</span></div>
            <h3>Run the official image</h3>
            <div class="mini-code"><code><span>$</span> docker run --rm -it -p 5000:80 -p 2525:25 -p 110:110 rnwood/smtp4dev</code><button class="copy-btn" type="button" data-copy="docker run --rm -it -p 5000:80 -p 2525:25 -p 110:110 rnwood/smtp4dev" aria-label="Copy Docker command">${icon('copy', 14)}<span data-copy-label>Copy</span></button></div>
            <p class="pc-note">Web UI: <code>localhost:5000</code> · SMTP: <code>localhost:2525</code> · POP3: <code>110</code>. Publish ports to <code>127.0.0.1</code> on shared networks.</p>
            <div class="pc-links"><span>Links</span>
              <a href="https://hub.docker.com/r/rnwood/smtp4dev/tags" target="_blank" rel="noopener noreferrer">Docker Hub tags <em>↗</em></a>
              <a href="${versionedDocsUrl(tag, 'docker-security')}">Docker security guide</a>
              <a href="${versionedDocsUrl(tag, 'installation')}#how-to-run-smtp4dev-in-docker">Docker installation docs</a>
            </div>
          </article>

          <article class="platform-card" id="install-noruntime">
            <div class="pc-head"><span class="pc-os">Any OS</span><span class="pc-method">no-runtime build</span></div>
            <h3>Bring your own .NET runtime</h3>
            <p class="pc-command"><span>$</span> dotnet smtp4dev.dll --smtpport=2525</p>
            <p class="pc-note">Small download for any platform with the .NET 10 runtime installed. Unzip, then run <code>dotnet smtp4dev.dll</code> from the extracted folder.</p>
            <div class="pc-links"><span>Direct downloads &amp; links</span>
              <a href="${asset(assets.noRuntime)}">No-runtime build <em>.zip</em></a>
              <a href="https://dotnet.microsoft.com/download/dotnet/10.0" target="_blank" rel="noopener noreferrer">.NET 10 runtime <em>↗</em></a>
              <a href="${RELEASES_URL}" target="_blank" rel="noopener noreferrer">All files on GitHub Releases <em>↗</em></a>
            </div>
          </article>

          <article class="platform-card" id="install-downloads">
            <div class="pc-head"><span class="pc-os">Every channel</span><span class="pc-method">index</span></div>
            <h3>All downloads &amp; registries</h3>
            <p class="pc-note">Prefer a package registry, release page or the source? Every official distribution channel is listed here.</p>
            <div class="pc-links pc-links-2col"><span>Official links</span>
              <a href="${asset(assets.winX64)}">Windows x64 <em>.zip</em></a>
              <a href="${asset(assets.winArm64)}">Windows ARM64 <em>.zip</em></a>
              <a href="${asset(assets.desktop)}">Windows Desktop GUI <em>.zip</em></a>
              <a href="${asset(assets.linuxX64)}">Linux x64 <em>.zip</em></a>
              <a href="${asset(assets.linuxArm64)}">Linux ARM64 <em>.zip</em></a>
              <a href="${asset(assets.linuxArm)}">Linux ARM 32-bit <em>.zip</em></a>
              <a href="${asset(assets.linuxMusl)}">Linux musl x64 <em>.zip</em></a>
              <a href="${asset(assets.noRuntime)}">No-runtime build <em>.zip</em></a>
              <a href="${RELEASES_URL}" target="_blank" rel="noopener noreferrer">GitHub Releases <em>↗</em></a>
              <a href="https://www.nuget.org/packages/Rnwood.Smtp4dev" target="_blank" rel="noopener noreferrer">NuGet package <em>↗</em></a>
              <a href="https://hub.docker.com/r/rnwood/smtp4dev" target="_blank" rel="noopener noreferrer">Docker Hub image <em>↗</em></a>
              <a href="${GITHUB_URL}" target="_blank" rel="noopener noreferrer">Source on GitHub <em>↗</em></a>
              <a href="${versionedDocsUrl(tag, 'installation')}">All installation methods</a>
            </div>
          </article>
        </div>
        <div class="install-foot"><span>Using our SMTP port 2525 in examples? Start with <code>smtp4dev --smtpport=2525</code> or publish <code>-p 2525:25</code> in Docker.</span><a href="${versionedDocsUrl(tag, 'installation')}">Full installation instructions ${icon('arrow', 14)}</a></div>
      </div>
    </section>
  </main>

  ${siteFooter({ latestVersion: latest.tag })}
</div>
${renderSearchDialog()}
</body>
</html>`;
}

/* ───────────────────────────── Guides index ───────────────────────────── */

export function renderGuidesIndex({ docs, guidesData, integration }) {
  const latest = docs.latest;
  const { guides, categories, categoryById } = guidesData;
  const title = `Email testing guides — configure any app for smtp4dev`;
  const description = `Step-by-step guides for testing emails from ${guides.length} frameworks, apps and tools with smtp4dev on localhost. Verified SMTP settings, snippets and official docs.`;
  const jsonLd = [
    {
      '@context': 'https://schema.org',
      '@type': 'CollectionPage',
      name: 'smtp4dev email testing guides',
      description,
      url: absUrl('guides/'),
      inLanguage: 'en',
      isPartOf: { '@type': 'WebSite', name: 'smtp4dev', url: absUrl('') },
      mainEntity: {
        '@type': 'ItemList',
        numberOfItems: guides.length,
        itemListElement: guides.map((g, i) => ({
          '@type': 'ListItem',
          position: i + 1,
          name: g.h1,
          url: absUrl(`guides/${g.slug}/`),
        })),
      },
    },
    breadcrumbLd([
      { name: 'Home', path: '' },
      { name: 'Guides', path: 'guides/' },
    ]),
  ];

  const categoryNav = categories
    .map((c) => {
      const count = guidesData.byCategory.get(c.id).length;
      return `<a href="#${c.id}" data-category-jump="${c.id}"><span>${escapeHtml(c.name)}</span><b>${count}</b></a>`;
    })
    .join('\n');

  const sections = categories
    .map((cat, idx) => {
      const items = guidesData.byCategory.get(cat.id);
      const cards = items
        .map((g) => {
          const haystack = `${g.name} ${g.short} ${g.slug} ${cat.name}`.toLowerCase();
          return `<a class="guide-card" href="${href(`guides/${g.slug}/`)}" data-guide-card data-search="${escapeHtml(haystack)}">
            <div class="gc-top"><span class="gc-num">${String(idx + 1).padStart(2, '0')} · ${escapeHtml(cat.name)}</span><span class="gc-arrow">${icon('arrow', 17)}</span></div>
            <h3>${escapeHtml(g.name)}</h3>
            <p>${escapeHtml(g.short)}</p>
            <span class="gc-more">Test ${escapeHtml(g.name)} emails ${icon('arrow', 13)}</span>
          </a>`;
        })
        .join('\n');
      return `<section class="guide-category" id="${cat.id}" data-guide-section>
        <div class="gc-head">
          <div class="gc-head-num">${String(idx + 1).padStart(2, '0')}</div>
          <div><div class="gc-kicker">${escapeHtml(cat.kicker)}</div><h2>${escapeHtml(cat.name)}</h2><p>${escapeHtml(cat.description)}</p></div>
          <span class="gc-count" data-category-count>${items.length} guides</span>
        </div>
        <div class="guide-cards">
          ${cards}
        </div>
      </section>`;
    })
    .join('\n');

  return `${head({
    title,
    description,
    canonicalPath: 'guides/',
    ogType: 'website',
    jsonLd,
    bodyClass: 'guides-index-page',
  })}
<div class="guides-view">
  ${siteHeader({ active: 'guides', latestVersion: latest.tag })}
  <main>
    <section class="guides-hero">
      <div class="wrap guides-hero-grid">
        <div>
          <div class="eyebrow">Email testing guides · ${guides.length} walkthroughs</div>
          <h1>Make your app's email land on <em>localhost</em> — not in a customer's inbox.</h1>
          <p class="lede">Find your framework, platform or tool below for specific, verified SMTP settings and a short walkthrough. Every guide points at the same local smtp4dev instance, so you can switch stacks without relearning how to test email.</p>
          <div class="guide-hero-meta"><span><b>${guides.length}</b> guides</span><span><b>${categories.length}</b> categories</span><span>Updated for <b>smtp4dev v${escapeHtml(latest.tag)}</b></span></div>
        </div>
        <aside class="smtp-card hero-smtp-card" aria-label="smtp4dev SMTP settings">
          <div class="smtp-card-head"><span class="sc-dot"></span><span>Point anything here</span><em>SMTP settings</em></div>
          <dl class="smtp-settings">
            <div><dt>Host</dt><dd><code>localhost</code></dd></div>
            <div><dt>Port</dt><dd><code>25</code> <span>or</span> <code>2525</code></dd></div>
            <div><dt>Encryption</dt><dd><code>None</code> <span class="sc-note">TLS off by default</span></dd></div>
            <div><dt>Authentication</dt><dd><code>None</code> <span class="sc-note">any credentials accepted</span></dd></div>
          </dl>
          <div class="smtp-card-foot"><span>In Docker? Use the smtp4dev service name or <code>host.docker.internal</code> instead of localhost.</span></div>
        </aside>
      </div>
    </section>

    ${integration ? renderIntegrationPromo(integration) : ''}

    <section class="guides-directory">
      <div class="wrap">
        <div class="directory-bar">
          <label class="guide-filter"><span class="sr-only">Filter guides</span>${icon('search', 17)}<input type="search" id="guide-filter" placeholder="Filter by framework, app or platform…" autocomplete="off"></label>
          <nav class="category-jumps" aria-label="Guide categories">${categoryNav}</nav>
        </div>
        <div class="filter-empty" id="guide-filter-empty" hidden>No guides match that search. Try “node”, “wordpress”, “jenkins” or <button type="button" id="guide-filter-clear">clear the filter</button>.</div>
        ${sections}
        <div class="directory-missing">
          <div><div class="section-kicker"><span>Missing your stack?</span><span>It probably speaks SMTP</span></div><h2 class="display">If it can send SMTP, it can send to smtp4dev.</h2></div>
          <div><p>Set the SMTP host to <code>localhost</code> (or <code>host.docker.internal</code> / the service name from inside a container), use port <code>2525</code> if you started smtp4dev with <code>--smtpport=2525</code>, and turn TLS and authentication off. If the app insists on credentials, any username and password are accepted by default.</p><p><a class="text-link" href="${versionedDocsUrl(latest.tag, 'configuring-clients')}">Read the generic client configuration guide ${icon('arrow', 14)}</a></p></div>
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

/* ───────────────────────────── Guide pages ───────────────────────────── */

function hostOf(url) {
  try {
    return new URL(url).hostname.replace(/^www\./, '');
  } catch {
    return '';
  }
}

function guideToc(guide) {
  const items = [
    { id: 'configure', label: 'Configure & send', level: 2 },
    { id: 'steps', label: 'Step by step', level: 2 },
    ...guide.steps.map((s, i) => ({ id: `step-${i + 1}`, label: s.title, level: 3 })),
    { id: 'verify', label: 'Verify in smtp4dev', level: 2 },
  ];
  if (guide.notes?.length || guide.caveat) items.push({ id: 'notes', label: 'Things to watch out for', level: 2 });
  items.push({ id: 'official-docs', label: 'Official documentation', level: 2 });
  return items;
}

export function renderGuidePage({ docs, guidesData, guide, integration }) {
  const latest = docs.latest;
  const category = guidesData.categoryById.get(guide.category);
  const integrationArticle = integration?.byGuideSlug.get(guide.slug);
  const title = /smtp4dev/i.test(guide.metaTitle) ? guide.metaTitle : `${guide.metaTitle} | smtp4dev`;
  let description = guide.metaDescription;
  if (description.length > 158) description = description.slice(0, 155).trimEnd() + '…';
  const canonicalPath = `guides/${guide.slug}/`;
  const toc = guideToc(guide);
  const reading = readingMinutes(
    [guide.intro, guide.snippet?.code, ...guide.steps.map((s) => `${s.title} ${s.text}`), ...(guide.notes || []), guide.caveat || ''].join(' ')
  );
  const dateModified = new Date().toISOString().slice(0, 10);

  const jsonLd = [
    {
      '@context': 'https://schema.org',
      '@type': 'TechArticle',
      headline: guide.h1,
      description,
      inLanguage: 'en',
      dateModified,
      articleSection: category.name,
      keywords: [guide.name, 'smtp4dev', 'email testing', 'SMTP', 'localhost', 'development'],
      url: absUrl(canonicalPath),
      mainEntityOfPage: { '@type': 'WebPage', '@id': absUrl(canonicalPath) },
      author: { '@type': 'Organization', name: 'smtp4dev contributors', url: absUrl('') },
      publisher: {
        '@type': 'Organization',
        name: 'smtp4dev',
        logo: { '@type': 'ImageObject', url: absUrl('assets/brand/logo.png') },
      },
      isPartOf: { '@type': 'WebSite', name: 'smtp4dev', url: absUrl('') },
      about: { '@type': 'Thing', name: guide.name },
    },
    breadcrumbLd([
      { name: 'Home', path: '' },
      { name: 'Guides', path: 'guides/' },
      { name: category.name, path: `guides/#${category.id}` },
      { name: guide.h1, path: canonicalPath },
    ]),
  ];

  const stepsHtml = guide.steps
    .map(
      (step, i) => `<li class="guide-step" id="step-${i + 1}">
        <span class="gs-num" aria-hidden="true">${String(i + 1).padStart(2, '0')}</span>
        <div class="gs-body">
          <h3>${escapeHtml(step.title)}</h3>
          <div class="step-body">${renderMarkdown(step.text)}</div>
        </div>
      </li>`
    )
    .join('\n');

  const notes = [...(guide.notes || [])];
  if (guide.caveat) notes.unshift(guide.caveat);
  const notesHtml = notes.length
    ? `<section class="guide-notes" id="notes">
        <h2>Things to watch out for</h2>
        <div class="notes-card">${icon('info', 19)}<ul>${notes.map((n) => `<li>${renderMarkdown(n).replace(/^<p>|<\/p>\s*$/g, '')}</li>`).join('')}</ul></div>
      </section>`
    : '';

  const docsHtml = guide.officialDocs
    .map((d) =>
      d.internal
        ? `<a class="source-card source-card-internal" href="${versionedDocsUrl(latest.tag, d.docSlug || '') + (d.hash || '')}">
        <span class="src-ico">${icon('book', 18)}</span>
        <span class="src-txt"><b>${escapeHtml(d.label)}</b><em>smtp4dev docs</em></span>
        ${icon('arrow', 15)}
      </a>`
        : `<a class="source-card" href="${escapeHtml(d.url)}" target="_blank" rel="noopener noreferrer">
        <span class="src-ico">${icon('book', 18)}</span>
        <span class="src-txt"><b>${escapeHtml(d.label)}</b><em>${escapeHtml(hostOf(d.url))}</em></span>
        ${icon('external', 15)}
      </a>`
    )
    .join('\n');

  const tocHtml = toc
    .map((t) => `<a class="toc-link level-${t.level}" href="#${t.id}" data-toc-link="${t.id}">${escapeHtml(t.label)}</a>`)
    .join('\n');

  const sameCat = guidesData.byCategory.get(category.id).filter((g) => g.slug !== guide.slug);
  const related = [...sameCat, ...guidesData.guides.filter((g) => g.category !== guide.category && !sameCat.includes(g))]
    .filter((g) => g.slug !== guide.slug)
    .slice(0, 4);
  const sideGuides = sameCat.slice(0, 5);

  const idx = guidesData.guides.findIndex((g) => g.slug === guide.slug);
  const prev = idx > 0 ? guidesData.guides[idx - 1] : null;
  const next = idx >= 0 && idx < guidesData.guides.length - 1 ? guidesData.guides[idx + 1] : null;

  const allGuides = guidesData.guides.length;
  const dockerNote = guide.dockerNote || category.defaultDockerNote || '';

  return `${head({
    title,
    description,
    canonicalPath,
    ogType: 'article',
    jsonLd,
    bodyClass: 'guide-page',
    extraBodyAttrs: `data-guide-slug="${escapeHtml(guide.slug)}" data-guide-category="${escapeHtml(guide.category)}"`,
  })}
<div class="guides-view">
  ${siteHeader({ active: 'guides', latestVersion: latest.tag })}
  <main>
    <article class="guide-article-wrap">
      <header class="guide-hero">
        <div class="wrap guide-hero-grid">
          <div class="guide-hero-copy">
            <nav class="crumbs" aria-label="Breadcrumb"><a href="${href('')}">Home</a><span>/</span><a href="${href('guides/')}">Guides</a><span>/</span><span>${escapeHtml(category.name)}</span></nav>
            <div class="eyebrow">Email testing guide · ${escapeHtml(category.name)}</div>
            <h1>${escapeHtml(guide.h1)}</h1>
            <p class="lede">${escapeHtml(guide.intro)}</p>
            <div class="guide-byline">
              <span>${icon('clock', 14)} ${reading} min read</span>
              <span>${icon('check', 14)} Updated for smtp4dev v${escapeHtml(latest.tag)}</span>
              <span>${icon('book', 14)} ${guide.officialDocs.length} official source${guide.officialDocs.length === 1 ? '' : 's'}</span>
            </div>
            ${integrationArticle ? `<a class="guide-testing-link" href="${href(`guides/integration-testing/${integrationArticle.slug}/`)}">
              <span class="gtl-ico">${icon('terminal', 18)}</span>
              <span><b>Tested integration testing guide for ${escapeHtml(guide.name)}</b><em>Complete app + two executed tests: CLI stdout capture and REST API assertions →</em></span>
            </a>` : ''}
          </div>
          <aside class="smtp-card hero-smtp-card" aria-label="smtp4dev SMTP settings for this guide">
            <div class="smtp-card-head"><span class="sc-dot"></span><span>SMTP settings for smtp4dev</span><em>Local</em></div>
            <dl class="smtp-settings">
              <div><dt>Host</dt><dd><code>localhost</code></dd></div>
              <div><dt>Port</dt><dd><code>2525</code> <span class="sc-note">or your configured port (default 25)</span></dd></div>
              <div><dt>Encryption</dt><dd><code>None</code></dd></div>
              <div><dt>Authentication</dt><dd><code>None</code> <span class="sc-note">or any credentials</span></dd></div>
            </dl>
            <div class="smtp-card-foot"><span>${dockerNote ? escapeHtml(dockerNote) : 'Inside a container? Use the smtp4dev service name or <code>host.docker.internal</code> instead of localhost.'}</span></div>
          </aside>
        </div>
      </header>

      <div class="wrap guide-shell">
        <div class="guide-main">
          <section class="guide-configure" id="configure">
            <div class="section-kicker"><span>Copy &amp; adapt</span><span>${escapeHtml(guide.snippet.label || guide.snippet.language || 'Snippet')}</span></div>
            <h2>Configure ${escapeHtml(guide.name)} to send through smtp4dev</h2>
            <p class="guide-lead">Point ${escapeHtml(guide.name)} at your local instance. The example below assumes smtp4dev is running with SMTP on port <code>2525</code> — start it with <code>smtp4dev --smtpport=2525</code>, or use port <code>25</code> (smtp4dev's default) and change the port in the snippet.</p>
            ${renderSnippetBlock(guide.snippet)}
            <p class="guide-footnote">${icon('info', 14)} <span>Not running yet? Install with <code>winget install smtp4dev</code> or <code>docker run --rm -it -p 5000:80 -p 2525:25 rnwood/smtp4dev</code>, then open <code>http://localhost:5000</code>.</span></p>
          </section>

          <section class="guide-steps-section" id="steps">
            <div class="section-kicker"><span>Walkthrough</span><span>${guide.steps.length} steps</span></div>
            <h2>Step by step</h2>
            <ol class="guide-steps">
              ${stepsHtml}
            </ol>
          </section>

          <section class="guide-verify" id="verify">
            <div class="section-kicker"><span>Proof it worked</span><span>Web UI + REST API</span></div>
            <h2>Check the message in smtp4dev</h2>
            <p>Open <a href="http://localhost:5000" target="_blank" rel="noopener noreferrer">http://localhost:5000</a>. Your message should appear in the <b>Messages</b> list under the mailbox it matched. Open it to inspect the rendered HTML, headers, raw source, MIME parts and HTML compatibility analysis. If it never arrived, check the <b>Sessions</b> tab to see the exact SMTP conversation.</p>
            <div class="verify-api">
              <div><b>Prefer the API?</b><span>Poll captured messages from your terminal or test suite:</span></div>
              ${renderSnippetBlock({ language: 'bash', label: 'Terminal', code: 'curl -s "http://localhost:5000/api/Messages?pageSize=50"' })}
            </div>
          </section>

          ${notesHtml}

          <section class="guide-sources" id="official-docs">
            <div class="section-kicker"><span>Go to the source</span><span>Official documentation</span></div>
            <h2>Official documentation</h2>
            <p>These settings follow the current documentation for ${escapeHtml(guide.name)}. Check the official pages for version-specific details before upgrading.</p>
            <div class="source-list">
              ${docsHtml}
            </div>
          </section>

          <nav class="guide-pager" aria-label="More guides">
            ${prev ? `<a class="pager-prev" href="${href(`guides/${prev.slug}/`)}"><span>← Previous guide</span><b>${escapeHtml(prev.name)}</b></a>` : `<a class="pager-prev" href="${href('guides/')}"><span>← All guides</span><b>Browse the directory</b></a>`}
            ${next ? `<a class="pager-next" href="${href(`guides/${next.slug}/`)}"><span>Next guide →</span><b>${escapeHtml(next.name)}</b></a>` : `<a class="pager-next" href="${href('guides/')}"><span>All guides →</span><b>Back to the directory</b></a>`}
          </nav>
        </div>

        <aside class="guide-aside" aria-label="On this page and related guides">
          <div class="aside-sticky">
            <div class="toc-label">On this page</div>
            <div class="toc-links">
              ${tocHtml}
            </div>
            ${sideGuides.length ? `<div class="aside-card">
              <div class="ac-kicker">More in ${escapeHtml(category.name)}</div>
              <ul class="aside-links">${sideGuides.map((g) => `<li><a href="${href(`guides/${g.slug}/`)}">${escapeHtml(g.name)} ${icon('arrow', 12)}</a></li>`).join('')}</ul>
              <a class="aside-all" href="${href(`guides/#${category.id}`)}">All ${guidesData.byCategory.get(category.id).length} guides in this category ${icon('arrow', 12)}</a>
            </div>` : ''}
            <div class="aside-card aside-card-dark">
              <div class="ac-kicker light">New to smtp4dev?</div>
              <b>Catch your first email in under a minute.</b>
              <div class="mini-code"><code><span>$</span> winget install smtp4dev</code><button class="copy-btn" type="button" data-copy="winget install smtp4dev" aria-label="Copy winget command">${icon('copy', 14)}<span data-copy-label>Copy</span></button></div>
              <a href="${versionedDocsUrl(latest.tag, '')}">Read the documentation ${icon('arrow', 13)}</a>
            </div>
          </div>
        </aside>
      </div>
    </article>

    <section class="related-guides">
      <div class="wrap">
        <div class="section-kicker"><span>Keep testing</span><span>${allGuides} guides in the directory</span></div>
        <div class="related-head"><h2 class="display">Next, point something else at localhost.</h2><a class="btn btn-ghost" href="${href('guides/')}">All guides ${icon('arrow', 15)}</a></div>
        <div class="mini-guides">
          ${related.map((g) => `<a class="mini-guide" href="${href(`guides/${g.slug}/`)}"><span class="mg-cat">${escapeHtml(g.categoryName)}</span><b>${escapeHtml(g.h1)}</b><span class="mg-more">Read guide ${icon('arrow', 14)}</span></a>`).join('\n')}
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

/* ───────────────────────────── 404 ───────────────────────────── */

export function render404({ docs }) {
  const latest = docs.latest;
  return `${head({
    title: 'Return to sender — page not found — smtp4dev',
    description: 'This page could not be found on the smtp4dev website.',
    canonicalPath: '404.html',
    robots: 'noindex,follow',
    bodyClass: 'not-found-page',
  })}
<div class="not-found-view">
  ${siteHeader({ active: '', latestVersion: latest.tag })}
  <main class="not-found">
    <div class="wrap not-found-grid">
      <div>
        <div class="eyebrow">Return to sender · 404</div>
        <h1>This message bounced.</h1>
        <p class="lede">The page you were looking for isn't in this mailbox. It may have moved, or the link may have been mistyped. Try the documentation, browse the email testing guides, or head back to base.</p>
        <div class="cta-row"><a class="btn btn-primary" href="${href('')}">Back to smtp4dev ${icon('arrow', 15)}</a><a class="text-link" href="${href('guides/')}">Browse the guides ${icon('arrow', 14)}</a></div>
      </div>
      <div class="not-found-card">
        <div class="postcard-top"><span>Delivery status notification</span><span>smtp4dev / 404</span></div>
        <div class="bounce-lines"><span>550 5.1.1 The requested page does not exist.</span><span>Action: try <a href="${versionedDocsUrl(latest.tag, '')}">the docs</a> or <a href="${href('guides/')}">the guides</a>.</span><span>Status: never delivered to a real customer.</span></div>
      </div>
    </div>
  </main>
  ${siteFooter({ latestVersion: latest.tag })}
</div>
</body>
</html>`;
}
