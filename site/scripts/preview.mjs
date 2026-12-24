import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { BASE_PATH, DIST_DIR } from './lib/common.mjs';

const PORT = Number(process.env.PORT || 4173);
const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.xml': 'application/xml; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.svg': 'image/svg+xml',
  '.ico': 'image/x-icon',
  '.webp': 'image/webp',
  '.woff2': 'font/woff2',
};

function send(res, status, file) {
  const ext = path.extname(file).toLowerCase();
  res.writeHead(status, { 'Content-Type': TYPES[ext] || 'application/octet-stream', 'Cache-Control': 'no-store' });
  fs.createReadStream(file).pipe(res);
}

const server = http.createServer((req, res) => {
  try {
    const url = new URL(req.url, `http://localhost:${PORT}`);
    let pathname = decodeURIComponent(url.pathname);
    if (pathname === '/' && BASE_PATH !== '/') {
      res.writeHead(302, { Location: BASE_PATH });
      return res.end();
    }
    if (BASE_PATH !== '/' && !pathname.startsWith(BASE_PATH)) {
      res.writeHead(404, { 'Content-Type': 'text/html; charset=utf-8' });
      return res.end(`<p>This preview is served under <a href="${BASE_PATH}">${BASE_PATH}</a>.</p>`);
    }
    let rel = pathname.slice(BASE_PATH.length);
    if (rel === '' || rel.endsWith('/')) rel += 'index.html';
    const file = path.resolve(DIST_DIR, rel);
    if (!file.startsWith(path.resolve(DIST_DIR))) {
      res.writeHead(403);
      return res.end('Forbidden');
    }
    if (fs.existsSync(file) && fs.statSync(file).isFile()) return send(res, 200, file);
    const notFound = path.join(DIST_DIR, '404.html');
    if (fs.existsSync(notFound)) return send(res, 404, notFound);
    res.writeHead(404);
    res.end('Not found');
  } catch (error) {
    res.writeHead(500, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end(String(error));
  }
});

server.listen(PORT, '127.0.0.1', () => {
  console.log(`smtp4dev website preview: http://localhost:${PORT}${BASE_PATH}`);
});
