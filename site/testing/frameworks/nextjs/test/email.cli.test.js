import { spawn } from 'node:child_process';
import net from 'node:net';
import { afterAll, beforeAll, expect, test } from 'vitest';
import { POST } from '../app/api/welcome/route.js';

const BIN = process.env.SMTP4DEV_BIN || 'smtp4dev';
const SMTP_PORT = 2525;

let child;
let stdout = '';
let exited;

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

beforeAll(async () => {
  child = spawn(BIN, [
    '--delivertostdout=*',
    '--exitafter=1',
    `--smtpport=${SMTP_PORT}`,
    '--imapport=0',
    '--pop3port=0',
    '--db=',
    '--nousersettings',
    '--urls=http://127.0.0.1:0',
  ], { stdio: ['ignore', 'pipe', 'ignore'] });
  child.stdout.setEncoding('utf8');
  child.stdout.on('data', (chunk) => { stdout += chunk; });
  exited = new Promise((resolve) => child.once('exit', (code) => resolve(code)));
  await waitForPort(SMTP_PORT);
});

afterAll(() => {
  if (child && child.exitCode === null) child.kill();
});

test('captures the Route Handler email from smtp4dev stdout', async () => {
  process.env.SMTP_HOST = '127.0.0.1';
  process.env.SMTP_PORT = String(SMTP_PORT);

  const response = await POST(new Request('http://localhost/api/welcome', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ name: 'Ada', to: 'ada@example.com' }),
  }));
  expect(response.status).toBe(202);
  expect(await response.json()).toEqual({ queued: true });

  const exitCode = await Promise.race([
    exited,
    new Promise((_, reject) => setTimeout(() => reject(new Error('smtp4dev did not exit')), 15_000)),
  ]);
  expect(exitCode).toBe(0);

  const begin = stdout.indexOf('--- BEGIN SMTP4DEV MESSAGE ---');
  const end = stdout.indexOf('--- END SMTP4DEV MESSAGE ---');
  expect(begin).toBeGreaterThanOrEqual(0);
  expect(end).toBeGreaterThan(begin);
  const raw = stdout.slice(begin + '--- BEGIN SMTP4DEV MESSAGE ---'.length, end).trim();

  expect(raw).toMatch(/^To: ada@example\.com\r?$/m);
  expect(raw).toMatch(/^Subject: Welcome aboard\r?$/m);
  expect(raw).toContain('Hello Ada, your account is ready.');
});
