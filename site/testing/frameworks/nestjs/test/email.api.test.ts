import 'reflect-metadata';
import { spawn, ChildProcess } from 'node:child_process';
import net from 'node:net';
import { INestApplication } from '@nestjs/common';
import { Test } from '@nestjs/testing';
import request from 'supertest';
import { AppModule } from '../src/app.module';

const BIN = process.env.SMTP4DEV_BIN || 'smtp4dev';
const SMTP_PORT = 2526;
const HTTP_PORT = 5001;
const API = `http://127.0.0.1:${HTTP_PORT}`;

let app: INestApplication;
let child: ChildProcess;

function waitForPort(port: number, timeoutMs = 15_000): Promise<void> {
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

async function waitForApi(timeoutMs = 15_000): Promise<void> {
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
  process.env.SMTP_HOST = '127.0.0.1';
  process.env.SMTP_PORT = String(SMTP_PORT);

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

  const moduleRef = await Test.createTestingModule({ imports: [AppModule] }).compile();
  app = moduleRef.createNestApplication();
  await app.init();
});

beforeEach(async () => {
  const response = await fetch(`${API}/api/Messages/*`, { method: 'DELETE' });
  expect(response.ok).toBe(true);
});

afterAll(async () => {
  await app?.close();
  if (child && child.exitCode === null) {
    child.kill();
    await new Promise((resolve) => child.once('exit', resolve));
  }
});

test('asserts the welcome email through the smtp4dev REST API', async () => {
  await request(app.getHttpServer())
    .post('/welcome')
    .send({ name: 'Grace', to: 'grace@example.com' })
    .expect(202);

  let message: { id: string; subject: string; from: string; to: string[] } | undefined;
  const deadline = Date.now() + 10_000;
  while (!message) {
    const list = await (await fetch(`${API}/api/Messages?pageSize=50`)).json() as {
      results: { id: string; subject: string; from: string; to: string[] }[];
    };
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
