import { spawn } from 'node:child_process';
import net from 'node:net';
import { afterAll, beforeAll, beforeEach, expect, test } from 'vitest';
import { POST } from '../app/api/welcome/route.js';

const BIN = process.env.SMTP4DEV_BIN || 'smtp4dev';
const SMTP_PORT = 2526;
const HTTP_PORT = 5001;
const API = `http://127.0.0.1:${HTTP_PORT}`;

let child;

function waitForPort(port, timeoutMs = 15_000) {
  const deadline = Date.now() + timeoutMs;
  return new Promise((resolve, reject) => {
    const attempt = () => {
      const socket = net.connect({ host: '127.0.0.1', port });
      socket.once('connect', () => { socket.destroy(); resolve(); });
      socket.once('error', () => {
        socket.destroy();
        if (Date.now() > deadline) reject(new Error(`Port ${port} did not open`));
        else setTimeout(attempt, 100);
      });
    };
    attempt();
  });
}

async function waitForApi(timeoutMs = 15_000) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    try {
      const response = await fetch(`${API}/api/Messages?pageSize=50`);
      if (response.ok) return;
    } catch { /* not listening yet */ }
    if (Date.now() > deadline) throw new Error('smtp4dev API did not become ready');
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
}

beforeAll(async () => {
  child = spawn(BIN, [
    `--smtpport=${SMTP_PORT}`,
    `--urls=${API}`,
    '--imapport=0',
    '--pop3port=0',
    '--db=',
    '--nousersettings',
  ], { stdio: 'ignore' });
  await waitForPort(SMTP_PORT);
  await waitForApi();
});

beforeEach(async () => {
  const response = await fetch(`${API}/api/Messages/*`, { method: 'DELETE' });
  expect(response.ok).toBe(true);
});

afterAll(async () => {
  if (child && child.exitCode === null) {
    child.kill();
    await new Promise((resolve) => child.once('exit', resolve));
  }
});

test('asserts the Route Handler email through the smtp4dev REST API', async () => {
  process.env.SMTP_HOST = '127.0.0.1';
  process.env.SMTP_PORT = String(SMTP_PORT);

  const response = await POST(new Request('http://localhost/api/welcome', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ name: 'Grace', to: 'grace@example.com' }),
  }));
  expect(response.status).toBe(202);

  let message;
  const deadline = Date.now() + 10_000;
  while (!message) {
    const list = await (await fetch(`${API}/api/Messages?pageSize=50`)).json();
    message = list.results.find((item) => item.subject === 'Welcome aboard');
    if (!message) {
      if (Date.now() > deadline) throw new Error('Welcome email was not captured');
      await new Promise((resolve) => setTimeout(resolve, 150));
    }
  }

  expect(message.from).toBe('dev@example.com');
  expect(message.to).toContain('grace@example.com');

  const raw = await (await fetch(`${API}/api/Messages/${message.id}/raw`)).text();
  expect(raw).toContain('Subject: Welcome aboard');
  expect(raw).toContain('Hello Grace, your account is ready.');

  const plain = await (await fetch(`${API}/api/Messages/${message.id}/plaintext`)).text();
  expect(plain).toContain('Hello Grace, your account is ready.');
});
