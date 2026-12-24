import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(scriptDir, '..', '..');
const docsDir = path.join(root, 'docs');

const errors = [];

function walk(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walk(full));
    else if (entry.name.endsWith('.md')) out.push(full);
  }
  return out;
}

function rel(file) {
  return path.relative(root, file).replaceAll('\\', '/');
}

function checkLinks(file) {
  const text = fs.readFileSync(file, 'utf8');
  const linkRe = /!?\[[^\]]*\]\(([^)\s]+)(?:\s+["'][^"']*["'])?\)/g;
  let m;
  while ((m = linkRe.exec(text))) {
    let target = m[1].trim();
    if (target.startsWith('<') && target.endsWith('>')) target = target.slice(1, -1);
    if (!target || /^(https?:|mailto:|tel:|data:|\/\/|#)/i.test(target)) continue;
    const clean = decodeURIComponent(target.split('#')[0].split('?')[0]);
    if (!clean) continue;
    const resolved = path.resolve(path.dirname(file), clean);
    if (!fs.existsSync(resolved)) {
      const line = text.slice(0, m.index).split('\n').length;
      errors.push(`${rel(file)}:${line}: broken relative link "${target}"`);
    }
  }
}

function checkFences(file) {
  const lines = fs.readFileSync(file, 'utf8').split(/\r?\n/);
  let open = null;
  for (let i = 0; i < lines.length; i++) {
    const m = lines[i].match(/^\s{0,3}(`{3,}|~{3,})(.*)$/);
    if (!m) continue;
    const marker = m[1];
    const rest = m[2];
    if (!open) {
      open = { char: marker[0], len: marker.length, line: i + 1 };
    } else if (marker[0] === open.char && marker.length >= open.len && rest.trim() === '') {
      open = null;
    }
  }
  if (open) errors.push(`${rel(file)}:${open.line}: unclosed code fence`);
}

const files = [
  path.join(root, 'README.md'),
  path.join(root, 'CONTRIBUTING.md'),
  ...walk(docsDir),
];
for (const file of files) {
  checkLinks(file);
  checkFences(file);
}

const requiredDocs = [
  'README.md',
  'Getting-Started.md',
  'Installation.md',
  'Web-Interface.md',
  'Desktop-App.md',
  'TUI-Terminal.Gui.md',
  'Configuration.md',
  'Configuration-Reference.md',
  'Configuring-Clients.md',
  'TLS-SSL-for-SMTP.md',
  'HTTPS-TLS-SSL-for-the-web-interface.md',
  'Relay-and-Scripting.md',
  'IMAP-and-POP3.md',
  'Security-and-Authentication.md',
  'Docker-Security.md',
  'API.md',
  'Testing.md',
  'dev/README.md',
  'dev/development-guide.md',
  'dev/release-guide.md',
  'dev/pr-failure-notifications.md',
  'dev/pr-title-validation.md',
  'dev/CLA_MANAGEMENT.md',
  'dev/stress-test-memory-leak.md',
];
for (const doc of requiredDocs) {
  if (!fs.existsSync(path.join(docsDir, doc))) errors.push(`docs/${doc}: required documentation page is missing`);
}

// Every bindable configuration property must be mentioned in the reference page.
const reference = fs.readFileSync(path.join(docsDir, 'Configuration-Reference.md'), 'utf8');
const propertySources = [
  'Rnwood.Smtp4dev/Server/Settings/ServerOptionsSource.cs',
  'Rnwood.Smtp4dev/Server/Settings/RelayOptionsSource.cs',
  'Rnwood.Smtp4dev/Server/Settings/DesktopOptionsSource.cs',
  'Rnwood.Smtp4dev/Server/Settings/ClientOptions.cs',
];
const ignored = new Set(['IsEnabled', 'AutomaticEmailsString']);
for (const src of propertySources) {
  const text = fs.readFileSync(path.join(root, src), 'utf8');
  for (const m of text.matchAll(/public\s+(?!record\b)(?:static\s+)?[\w<>?\[\]]+\s+(\w+)\s*(?:\{|;|=)/g)) {
    const name = m[1];
    if (ignored.has(name)) continue;
    if (!new RegExp(`\\b${name}\\b`).test(reference)) {
      errors.push(`docs/Configuration-Reference.md: missing config property "${name}" (from ${src})`);
    }
  }
}

// Every CLI option registered in CommandLineParser must be documented in the reference.
const cliParser = fs.readFileSync(path.join(root, 'Rnwood.Smtp4dev/CommandLineParser.cs'), 'utf8');
const seenFlags = new Set();
for (const m of cliParser.matchAll(/(?:\{\s*|options\.Add\(\s*)"([^"]+)"/g)) {
  for (const alias of m[1].split('|')) {
    const name = alias.replace(/=$/, '');
    if (!name || name.length < 2 || seenFlags.has(name.toLowerCase())) continue;
    seenFlags.add(name.toLowerCase());
    if (!new RegExp(`--${name}(?!\\w)`, 'i').test(reference)) {
      errors.push(`docs/Configuration-Reference.md: missing CLI option "--${name}" (from CommandLineParser.cs)`);
    }
  }
}

// appsettings.json must use the bound desktop section name and remain valid JSONC.
const appsettingsPath = path.join(root, 'Rnwood.Smtp4dev', 'appsettings.json');
const appsettings = fs.readFileSync(appsettingsPath, 'utf8');
if (/"DesktopSettings"\s*:/.test(appsettings)) errors.push('Rnwood.Smtp4dev/appsettings.json: use "DesktopOptions", not "DesktopSettings"');
let stripped = '';
let inString = false;
let escaped = false;
for (let i = 0; i < appsettings.length; i++) {
  const c = appsettings[i];
  const n = appsettings[i + 1];
  if (inString) {
    stripped += c;
    if (escaped) escaped = false;
    else if (c === '\\') escaped = true;
    else if (c === '"') inString = false;
    continue;
  }
  if (c === '"') { inString = true; stripped += c; continue; }
  if (c === '/' && n === '/') { while (i < appsettings.length && appsettings[i] !== '\n') i++; continue; }
  if (c === '/' && n === '*') { i += 2; while (i < appsettings.length && !(appsettings[i] === '*' && appsettings[i + 1] === '/')) i++; i++; continue; }
  stripped += c;
}
try {
  JSON.parse(stripped);
} catch (e) {
  errors.push(`Rnwood.Smtp4dev/appsettings.json: invalid JSONC: ${e.message}`);
}

if (errors.length) {
  console.error('Repository documentation checks failed:');
  for (const e of errors) console.error(`  - ${e}`);
  process.exit(1);
}
console.log(`✓ Repository docs checks passed (${files.length} markdown files, ${requiredDocs.length} required pages, ${propertySources.length} option classes)`);
