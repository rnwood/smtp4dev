import express from 'express';
import nodemailer from 'nodemailer';

export function createApp({ smtpHost = '127.0.0.1', smtpPort = 2525 } = {}) {
  const app = express();
  app.use(express.json());

  const transporter = nodemailer.createTransport({
    host: smtpHost,
    port: smtpPort,
    secure: false,
    ignoreTLS: true,
  });

  app.post('/welcome', async (req, res) => {
    const { name = 'friend', to = 'user@example.com' } = req.body ?? {};
    await transporter.sendMail({
      from: 'dev@example.com',
      to,
      subject: 'Welcome aboard',
      text: `Hello ${name}, your account is ready.`,
    });
    res.status(202).json({ queued: true });
  });

  return app;
}
