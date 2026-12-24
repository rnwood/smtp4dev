import 'reflect-metadata';
import { spawn, ChildProcess } from 'node:child_process';
import net from 'node:net';
import { INestApplication } from '@nestjs/common';
import { Test } from '@nestjs/testing';
import request from 'supertest';
import { AppModule } from '../src/app.module';

const BIN = process.env.SMTP4DEV_BIN || 'smtp4dev';
const SMTP_PORT = 2525;

let app: INestApplication;
let child: ChildProcess;
let stdout = '';
let exited: Promise<number | null>;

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

beforeAll(async () => {
  process.env.SMTP_HOST = '127.0.0.1';
  process.env.SMTP_PORT = String(SMTP_PORT);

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
  child.stdout!.setEncoding('utf8');
  child.stdout!.on('data', (chunk: string) => { stdout += chunk; });
  exited = new Promise((resolve) => child.once('exit', (code) => resolve(code)));
  await waitForPort(SMTP_PORT);

  const moduleRef = await Test.createTestingModule({ imports: [AppModule] }).compile();
  app = moduleRef.createNestApplication();
  await app.init();
});

afterAll(async () => {
  await app?.close();
  if (child && child.exitCode === null) child.kill();
});

test('captures the welcome email from smtp4dev stdout', async () => {
  await request(app.getHttpServer())
    .post('/welcome')
    .send({ name: 'Ada', to: 'ada@example.com' })
    .expect(202)
    .expect({ queued: true });

  const exitCode = await Promise.race([
    exited,
    new Promise<never>((_, reject) => setTimeout(() => reject(new Error('smtp4dev did not exit')), 15_000)),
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
