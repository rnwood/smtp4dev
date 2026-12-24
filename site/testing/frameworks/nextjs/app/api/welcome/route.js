import nodemailer from 'nodemailer';

export async function POST(request) {
  const { name = 'friend', to = 'user@example.com' } = await request.json();

  const transporter = nodemailer.createTransport({
    host: process.env.SMTP_HOST ?? '127.0.0.1',
    port: Number(process.env.SMTP_PORT ?? 2525),
    secure: false,
    ignoreTLS: true,
  });

  await transporter.sendMail({
    from: 'dev@example.com',
    to,
    subject: 'Welcome aboard',
    text: `Hello ${name}, your account is ready.`,
  });

  return Response.json({ queued: true }, { status: 202 });
}
