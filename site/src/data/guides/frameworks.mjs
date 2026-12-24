export default [
  {
    slug: 'dotnet-mailkit',
    name: 'ASP.NET Core / .NET with MailKit',
    short: 'Send test emails from ASP.NET Core or .NET apps using MailKit and smtp4dev.',
    metaTitle: 'Test .NET MailKit emails with smtp4dev',
    metaDescription: "Configure MailKit in ASP.NET Core to send through smtp4dev's localhost SMTP server on port 2525 with TLS off, then verify the captured message in the web UI.",
    intro: 'MailKit is a cross-platform SMTP client for .NET and the library Microsoft recommends over the legacy System.Net.Mail.SmtpClient. Connect it to smtp4dev on localhost:2525 with SecureSocketOptions.None to capture messages in the smtp4dev web UI.',
    snippet: {
      language: 'csharp',
      label: 'Program.cs',
      code: 'using MailKit;\nusing MailKit.Net.Smtp;\nusing MailKit.Security;\nusing MimeKit;\n\nvar message = new MimeMessage();\nmessage.From.Add(MailboxAddress.Parse("dev@example.com"));\nmessage.To.Add(MailboxAddress.Parse("recipient@example.com"));\nmessage.Subject = "Hello from smtp4dev";\nmessage.Body = new TextPart("plain") { Text = "Test email" };\n\nusing var client = new SmtpClient();\nawait client.ConnectAsync("localhost", 2525, SecureSocketOptions.None);\nawait client.SendAsync(message);\nawait client.DisconnectAsync(true);',
    },
    steps: [
      {
        title: 'Start smtp4dev on port 2525',
        text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.',
      },
      {
        title: 'Send with MailKit',
        text: "Run `dotnet add package MailKit`, then use this top-level code in a small console app's `Program.cs` or move the send block into a service in your ASP.NET Core app and call it. `SecureSocketOptions.None` disables TLS explicitly, and no `AuthenticateAsync` call is needed by default.",
      },
      {
        title: 'Verify delivery',
        text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages` to confirm the subject and body arrived.',
      },
      {
        title: 'Legacy SmtpClient option',
        text: 'If you must use `System.Net.Mail.SmtpClient`, set `new SmtpClient("localhost", 2525) { EnableSsl = false, Credentials = new NetworkCredential("dev", "dev") }` and call `SendMailAsync`; Microsoft recommends MailKit for new development.',
      },
    ],
    officialDocs: [
      { label: 'MailKit README: Sending Messages', url: 'https://github.com/jstedfast/MailKit#sending-messages' },
      { label: 'MailKit SmtpClient.ConnectAsync API', url: 'https://mimekit.net/docs/html/M_MailKit_Net_Smtp_SmtpClient_ConnectAsync_2.htm' },
      { label: 'Microsoft Learn: SmtpClient (legacy)', url: 'https://learn.microsoft.com/en-us/dotnet/api/system.net.mail.smtpclient?view=net-10.0' },
    ],
    notes: [
      'If you enable authentication, call `await client.AuthenticateAsync("dev", "dev");` after connecting; smtp4dev accepts any credentials while `SmtpAllowAnyCredentials` is true.',
      'In Docker, replace `localhost` with `host.docker.internal` (Docker Desktop; add `--add-host=host.docker.internal:host-gateway` on Linux), or use the Compose service name `smtp4dev` and port 25.',
    ],
  },
  {
    slug: 'nodejs-nodemailer',
    name: 'Nodemailer (Node.js)',
    short: 'Send test emails from Node.js with Nodemailer through smtp4dev.',
    metaTitle: 'Test Nodemailer emails with smtp4dev',
    metaDescription: "Point Nodemailer at smtp4dev's localhost SMTP server on port 2525 with TLS disabled, send a test message, then inspect it in the smtp4dev web UI.",
    intro: "Nodemailer's SMTP transport can deliver directly to smtp4dev with no TLS upgrade and no authentication. Setting secure: false and ignoreTLS: true keeps the connection plain on localhost:2525.",
    snippet: {
      language: 'javascript',
      label: 'send.js',
      code: "const nodemailer = require('nodemailer');\n\nconst transporter = nodemailer.createTransport({\n  host: 'localhost',\n  port: 2525,\n  secure: false,\n  ignoreTLS: true,\n});\n\ntransporter.sendMail({\n  from: 'dev@example.com',\n  to: 'recipient@example.com',\n  subject: 'Hello from smtp4dev',\n  text: 'Test email',\n}).then((info) => console.log('Sent:', info.messageId))\n  .catch((err) => {\n    console.error(err);\n    process.exitCode = 1;\n  });",
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Install and run', text: 'Run `npm install nodemailer`, save the snippet as `send.js`, then run `node send.js`.' },
      {
        title: 'Keep TLS and AUTH off',
        text: '`secure: false` prevents implicit TLS, but Nodemailer would still upgrade via STARTTLS if offered; `ignoreTLS: true` forces plaintext. Omitting `auth` sends without authentication, which smtp4dev allows by default.',
      },
      { title: 'Verify delivery', text: 'Check `http://localhost:5000` or `curl http://localhost:5000/api/messages` for the message subject `Hello from smtp4dev`.' },
    ],
    officialDocs: [
      { label: 'Nodemailer: SMTP transport', url: 'https://nodemailer.com/smtp' },
      { label: 'Nodemailer: Message configuration', url: 'https://nodemailer.com/message' },
    ],
    notes: [
      "If your code requires credentials, add `auth: { user: 'dev', pass: 'dev' }` to `createTransport`; smtp4dev accepts any credentials by default.",
      "In Docker, set `host: 'host.docker.internal'` (Docker Desktop; add `--add-host=host.docker.internal:host-gateway` on Linux) or use the Compose service name `smtp4dev` with port 25.",
    ],
  },
  {
    slug: 'nextjs-app-router-nodemailer',
    name: 'Next.js App Router with Nodemailer',
    short: 'Send test emails from a Next.js App Router Route Handler using Nodemailer and smtp4dev.',
    metaTitle: 'Test Next.js App Router emails with smtp4dev',
    metaDescription: "Add a Next.js App Router Route Handler that sends through smtp4dev's localhost SMTP server on port 2525 with TLS off, then check the captured email.",
    intro: 'A Next.js App Router Route Handler runs on the server, so it can use Nodemailer to deliver a test message to smtp4dev without exposing SMTP settings to the browser. Keep it on the default Node.js runtime and point it at localhost:2525 with TLS disabled.',
    snippet: {
      language: 'javascript',
      label: 'app/api/send-test/route.js',
      code: "import nodemailer from 'nodemailer';\n\nexport async function POST() {\n  const transporter = nodemailer.createTransport({\n    host: process.env.SMTP_HOST ?? 'localhost',\n    port: Number(process.env.SMTP_PORT ?? 2525),\n    secure: false,\n    ignoreTLS: true,\n  });\n\n  await transporter.sendMail({\n    from: 'dev@example.com',\n    to: 'recipient@example.com',\n    subject: 'Hello from smtp4dev',\n    text: 'Test email',\n  });\n\n  return Response.json({ ok: true });\n}",
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Install and add the handler', text: 'Run `npm install nodemailer`, save the Route Handler at `app/api/send-test/route.js`, then start `npm run dev`.' },
      { title: 'Trigger the Route Handler', text: 'Send `curl -X POST http://localhost:3000/api/send-test`; the handler returns `{"ok":true}` after `transporter.sendMail()` completes.' },
      {
        title: 'Verify and configure Docker',
        text: 'Check `http://localhost:5000` or `curl http://localhost:5000/api/messages`. For a Docker-hosted Next.js app, set `SMTP_HOST=host.docker.internal` (or the Compose service name `smtp4dev` with `SMTP_PORT=25`) in `.env.local`; keep these variables server-only (no `NEXT_PUBLIC_`).',
      },
    ],
    officialDocs: [
      { label: 'Next.js: Route Handlers', url: 'https://nextjs.org/docs/app/api-reference/file-conventions/route' },
      { label: 'Next.js: Environment Variables', url: 'https://nextjs.org/docs/app/guides/environment-variables' },
      { label: 'Nodemailer: SMTP transport', url: 'https://nodemailer.com/smtp' },
    ],
    notes: [
      'Nodemailer needs Node.js APIs, so keep this handler on the default Node.js runtime rather than the Edge runtime.',
      "To authenticate, add `auth: { user: 'dev', pass: 'dev' }` to `createTransport`; smtp4dev accepts any credentials by default.",
    ],
  },
  {
    slug: 'nestjs-mailer',
    name: 'NestJS with @nestjs-modules/mailer',
    short: 'Send test emails from NestJS through @nestjs-modules/mailer and smtp4dev.',
    metaTitle: 'Test NestJS Mailer emails with smtp4dev',
    metaDescription: "Configure @nestjs-modules/mailer to use smtp4dev's localhost SMTP server on port 2525 with TLS off, send a test email, and verify it in the web UI.",
    intro: '@nestjs-modules/mailer wraps Nodemailer, so its transport object accepts the same SMTP options. Configure MailerModule.forRoot() for smtp4dev on localhost:2525 with TLS disabled, then send through MailerService.sendMail().',
    snippet: {
      language: 'typescript',
      label: 'app.module.ts / mail.controller.ts',
      code: "// app.module.ts\nimport { Module } from '@nestjs/common';\nimport { MailerModule } from '@nestjs-modules/mailer';\nimport { MailController } from './mail.controller';\n\n@Module({\n  imports: [\n    MailerModule.forRoot({\n      transport: {\n        host: 'localhost',\n        port: 2525,\n        secure: false,\n        ignoreTLS: true,\n      },\n      defaults: { from: 'dev@example.com' },\n    }),\n  ],\n  controllers: [MailController],\n})\nexport class AppModule {}\n\n// mail.controller.ts\nimport { Controller, Get } from '@nestjs/common';\nimport { MailerService } from '@nestjs-modules/mailer';\n\n@Controller('send-test')\nexport class MailController {\n  constructor(private readonly mailer: MailerService) {}\n\n  @Get()\n  async sendTest() {\n    await this.mailer.sendMail({\n      to: 'recipient@example.com',\n      subject: 'Hello from smtp4dev',\n      text: 'Test email',\n    });\n    return { ok: true };\n  }\n}",
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      {
        title: 'Install and add the module',
        text: 'Run `npm install @nestjs-modules/mailer nodemailer` (v4 requires NestJS 11 or 12 and Nodemailer 8+). Place the two files in `src/`; `MailerModule.forRoot()` passes `transport` directly to Nodemailer.',
      },
      { title: 'Run and trigger', text: 'Start with `npm run start:dev`, then request `curl http://localhost:3000/send-test`. `MailerService.sendMail()` sends the message and the controller returns `{"ok":true}`.' },
      {
        title: 'Verify and configure Docker',
        text: 'Check `http://localhost:5000` or `curl http://localhost:5000/api/messages`. For env-driven config, use `MailerModule.forRootAsync()` with `ConfigService`; in a container set the host to `host.docker.internal` or the Compose service `smtp4dev` (port 25).',
      },
    ],
    officialDocs: [
      { label: 'NestJS Mailer: Configuration', url: 'https://nest-modules.github.io/mailer/guide/configuration' },
      { label: 'NestJS Mailer: Getting Started', url: 'https://nest-modules.github.io/mailer/guide/getting-started' },
      { label: 'NestJS Mailer: Sending Emails', url: 'https://nest-modules.github.io/mailer/guide/sending-emails' },
    ],
    notes: [
      "No `auth` block is needed; if you add one, `{ user: 'dev', pass: 'dev' }` works because smtp4dev accepts any credentials by default.",
      '`ignoreTLS: true` is a Nodemailer option passed through the NestJS mailer transport; without it, `secure: false` alone would still allow STARTTLS.',
    ],
  },
  {
    slug: 'python-smtplib',
    name: 'Python smtplib',
    short: "Send test emails with Python's built-in smtplib and smtp4dev.",
    metaTitle: 'Test Python smtplib emails with smtp4dev',
    metaDescription: "Use Python's standard library smtplib to send a plain test email to smtp4dev's localhost SMTP server on port 2525, then check the message in the web UI.",
    intro: "Python's standard library smtplib and email.message.EmailMessage can send a test message without any third-party package. Use a plain smtplib.SMTP connection to localhost:2525 and skip starttls() and login() for smtp4dev's default configuration.",
    snippet: {
      language: 'python',
      label: 'send_email.py',
      code: 'import smtplib\nfrom email.message import EmailMessage\n\nmsg = EmailMessage()\nmsg["From"] = "dev@example.com"\nmsg["To"] = "recipient@example.com"\nmsg["Subject"] = "Hello from smtp4dev"\nmsg.set_content("Test email")\n\nwith smtplib.SMTP("localhost", 2525) as server:\n    server.send_message(msg)',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Run the script', text: 'Save the snippet as `send_email.py` and run `python send_email.py`; nothing needs to be installed.' },
      {
        title: 'Keep the session plain',
        text: "`smtplib.SMTP` connects without TLS, so do not call `starttls()`. `send_message()` handles the SMTP envelope and headers, and no `login()` is needed with smtp4dev's default configuration.",
      },
      { title: 'Verify delivery', text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages` to inspect the captured email.' },
    ],
    officialDocs: [
      { label: 'Python docs: smtplib', url: 'https://docs.python.org/3/library/smtplib.html' },
      { label: 'Python docs: email examples', url: 'https://docs.python.org/3/library/email.examples.html' },
    ],
    notes: [
      "If authentication is enabled, add `server.login('dev', 'dev')` before `send_message`; smtp4dev accepts any credentials by default.",
      "In Docker, use `smtplib.SMTP('host.docker.internal', 2525)` or the Compose service name `smtp4dev` with port 25.",
    ],
  },
  {
    slug: 'django',
    name: 'Django',
    short: "Send test emails from Django through smtp4dev's SMTP backend.",
    metaTitle: 'Test Django emails with smtp4dev',
    metaDescription: "Configure Django's SMTP email backend to send through smtp4dev's localhost SMTP server on port 2525 with TLS off, then verify the message in the web UI.",
    intro: 'Django 6.1 configures email through the MAILERS setting, with the SMTP backend taking host, port, use_tls, and use_ssl inside OPTIONS. Point the default mailer at localhost:2525 with both TLS flags false to capture mail in smtp4dev.',
    snippet: {
      language: 'python',
      label: 'settings.py',
      code: 'MAILERS = {\n    "default": {\n        "BACKEND": "django.core.mail.backends.smtp.EmailBackend",\n        "OPTIONS": {\n            "host": "localhost",\n            "port": 2525,\n            "use_tls": False,\n            "use_ssl": False,\n        },\n    },\n}',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Configure MAILERS', text: 'In `settings.py`, define or replace `MAILERS` with the snippet. New Django 6.1 projects start with the console backend, so make sure `default` uses `django.core.mail.backends.smtp.EmailBackend`.' },
      {
        title: 'Send and verify',
        text: "Run `python manage.py shell -c \"from django.core.mail import send_mail; print(send_mail('Hello from smtp4dev', 'Test email', 'dev@example.com', ['recipient@example.com']))\"`; a return value of `1` means success. Check `http://localhost:5000` or `curl http://localhost:5000/api/messages`.",
      },
      {
        title: 'Django 6.0 and earlier',
        text: "On Django 6.0 and earlier, configure the legacy settings instead: `EMAIL_BACKEND = 'django.core.mail.backends.smtp.EmailBackend'`, `EMAIL_HOST = 'localhost'`, `EMAIL_PORT = 2525`, `EMAIL_USE_TLS = False`, and `EMAIL_USE_SSL = False`. In Django 6.1 these `EMAIL_*` settings are deprecated and will be removed in 2028.",
      },
    ],
    officialDocs: [
      { label: 'Django docs: Sending email', url: 'https://docs.djangoproject.com/en/stable/topics/email/' },
      { label: 'Django docs: Migrating email to mailers', url: 'https://docs.djangoproject.com/en/stable/howto/mailers-migration/' },
    ],
    notes: [
      "To enable SMTP AUTH, add `'username': 'dev'` and `'password': 'dev'` inside `OPTIONS`; smtp4dev accepts any credentials by default. Omit them to skip AUTH.",
      'In Docker, set `host` to `host.docker.internal` or the Compose service `smtp4dev` and `port` to 25.',
    ],
  },
  {
    slug: 'flask-mail',
    name: 'Flask-Mail',
    short: 'Send test emails from Flask with Flask-Mail and smtp4dev.',
    metaTitle: 'Test Flask-Mail emails with smtp4dev',
    metaDescription: "Configure Flask-Mail to send through smtp4dev's localhost SMTP server on port 2525 with TLS disabled, then inspect the captured test email in the web UI.",
    intro: "Flask-Mail reads its SMTP settings from Flask's standard config API. Set MAIL_SERVER to localhost, MAIL_PORT to 2525, and both TLS flags to False, then send a Message with mail.send().",
    snippet: {
      language: 'python',
      label: 'app.py',
      code: 'from flask import Flask\nfrom flask_mail import Mail, Message\n\napp = Flask(__name__)\napp.config.update(\n    MAIL_SERVER="localhost",\n    MAIL_PORT=2525,\n    MAIL_USE_TLS=False,\n    MAIL_USE_SSL=False,\n    MAIL_DEFAULT_SENDER="dev@example.com",\n)\nmail = Mail(app)\n\nwith app.app_context():\n    msg = Message(\n        subject="Hello from smtp4dev",\n        recipients=["recipient@example.com"],\n        body="Test email",\n    )\n    mail.send(msg)',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Install and run', text: 'Run `pip install Flask-Mail`, save the snippet as `app.py`, and run `python app.py`; the script creates the app, enters an app context, and sends immediately.' },
      {
        title: 'Configure transport',
        text: '`MAIL_USE_TLS=False` disables STARTTLS and `MAIL_USE_SSL=False` disables implicit TLS. Leave `MAIL_USERNAME` and `MAIL_PASSWORD` unset to skip AUTH; in a real Flask view, call `mail.send(msg)` inside the request instead of the top-level context block.',
      },
      { title: 'Verify delivery', text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages` to confirm the message was captured.' },
    ],
    officialDocs: [
      { label: 'Flask-Mail documentation', url: 'https://flask-mail.readthedocs.io/en/latest/' },
      { label: 'Flask-Mail repository', url: 'https://github.com/pallets-eco/flask-mail' },
    ],
    notes: [
      "If credentials are required, set `MAIL_USERNAME='dev'` and `MAIL_PASSWORD='dev'`; smtp4dev accepts any credentials by default.",
      'Flask-Mail suppresses sending when `app.testing` is true unless `MAIL_SUPPRESS_SEND=False` is explicitly set.',
      'In Docker, set `MAIL_SERVER` to `host.docker.internal` or the Compose service `smtp4dev` and `MAIL_PORT` to 25.',
    ],
  },
  {
    slug: 'fastapi-mail',
    name: 'FastAPI with fastapi-mail',
    short: 'Send test emails from FastAPI using fastapi-mail and smtp4dev.',
    metaTitle: 'Test FastAPI fastapi-mail emails with smtp4dev',
    metaDescription: "Configure fastapi-mail to send through smtp4dev's localhost SMTP server on port 2525 with STARTTLS and SSL off, then inspect the test email in the web UI.",
    intro: 'fastapi-mail exposes SMTP settings through ConnectionConfig and sends with FastMail. Set MAIL_SERVER to localhost, MAIL_PORT to 2525, and disable both STARTTLS and implicit TLS to send a test message from a FastAPI endpoint.',
    snippet: {
      language: 'python',
      label: 'main.py',
      code: 'from fastapi import FastAPI\nfrom fastapi_mail import ConnectionConfig, FastMail, MessageSchema, MessageType\n\nconf = ConnectionConfig(\n    MAIL_USERNAME="dev",\n    MAIL_PASSWORD="dev",\n    MAIL_FROM="dev@example.com",\n    MAIL_FROM_NAME="Dev",\n    MAIL_SERVER="localhost",\n    MAIL_PORT=2525,\n    MAIL_STARTTLS=False,\n    MAIL_SSL_TLS=False,\n    USE_CREDENTIALS=False,\n    VALIDATE_CERTS=False,\n)\nfm = FastMail(conf)\napp = FastAPI()\n\n@app.post("/send-test")\nasync def send_test():\n    message = MessageSchema(\n        subject="Hello from smtp4dev",\n        recipients=["recipient@example.com"],\n        body="Test email",\n        subtype=MessageType.plain,\n    )\n    await fm.send_message(message)\n    return {"ok": True}',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Install and run', text: 'Run `pip install "fastapi[standard]" fastapi-mail`, save the snippet as `main.py`, then start `fastapi dev main.py` (or `uvicorn main:app --reload`).' },
      {
        title: 'Trigger and verify',
        text: 'Send `curl -X POST http://127.0.0.1:8000/send-test`; the endpoint returns `{"ok":true}` after `await fm.send_message(message)`. Check `http://localhost:5000` or `curl http://localhost:5000/api/messages`.',
      },
      {
        title: 'Understand TLS and credentials',
        text: '`MAIL_STARTTLS=False` and `MAIL_SSL_TLS=False` disable STARTTLS and implicit TLS. `ConnectionConfig` still requires non-empty `MAIL_USERNAME` and `MAIL_PASSWORD`; `USE_CREDENTIALS=False` skips login, so `dev`/`dev` are placeholders. Set `USE_CREDENTIALS=True` to authenticate; smtp4dev accepts any credentials by default.',
      },
    ],
    officialDocs: [
      { label: 'fastapi-mail: Getting Started', url: 'https://sabuhish.github.io/fastapi-mail/getting-started/' },
      { label: 'fastapi-mail: Example', url: 'https://sabuhish.github.io/fastapi-mail/example/' },
    ],
    notes: [
      'In Docker, set `MAIL_SERVER` to `host.docker.internal` or the Compose service `smtp4dev` and `MAIL_PORT=25`.',
      '`VALIDATE_CERTS=False` avoids certificate verification for local or self-signed TLS; it has no effect while both TLS options are off.',
    ],
  },
  {
    slug: 'phpmailer',
    name: 'PHPMailer',
    short: 'Send test emails from PHP with PHPMailer and smtp4dev.',
    metaTitle: 'Test PHPMailer emails with smtp4dev',
    metaDescription: "Configure PHPMailer to send through smtp4dev's localhost SMTP server on port 2525 with TLS and auto-TLS off, then verify the message in the smtp4dev UI.",
    intro: "PHPMailer's SMTP mode uses Host, Port, SMTPAuth, SMTPSecure, and SMTPAutoTLS to control transport security. For smtp4dev, disable authentication, set SMTPSecure to an empty string, and turn off SMTPAutoTLS so messages arrive over plain SMTP on localhost:2525.",
    snippet: {
      language: 'php',
      label: 'send.php',
      code: "<?php\nuse PHPMailer\\PHPMailer\\PHPMailer;\nuse PHPMailer\\PHPMailer\\Exception;\n\nrequire __DIR__ . '/vendor/autoload.php';\n\n$mail = new PHPMailer(true);\n$mail->isSMTP();\n$mail->Host = 'localhost';\n$mail->Port = 2525;\n$mail->SMTPAuth = false;\n$mail->SMTPSecure = '';\n$mail->SMTPAutoTLS = false;\n$mail->setFrom('dev@example.com', 'Dev');\n$mail->addAddress('recipient@example.com');\n$mail->Subject = 'Hello from smtp4dev';\n$mail->Body = 'Test email';\n\ntry {\n    $mail->send();\n    echo \"Sent\\n\";\n} catch (Exception $e) {\n    echo \"Mailer Error: {$mail->ErrorInfo}\\n\";\n}",
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Install and run', text: 'Run `composer require phpmailer/phpmailer`, save the snippet as `send.php`, and run `php send.php`.' },
      {
        title: 'Understand the SMTP flags',
        text: "`isSMTP()` selects SMTP. Setting `$mail->SMTPSecure = ''` plus `$mail->SMTPAutoTLS = false` disables both implicit TLS and STARTTLS; `$mail->SMTPAuth = false` skips authentication.",
      },
      {
        title: 'Verify and debug',
        text: 'Check `http://localhost:5000` or `curl http://localhost:5000/api/messages`. If nothing arrives, temporarily add `$mail->SMTPDebug = PHPMailer\\PHPMailer\\SMTP::DEBUG_SERVER;` to print the SMTP conversation.',
      },
    ],
    officialDocs: [
      { label: 'PHPMailer README: A Simple Example', url: 'https://github.com/PHPMailer/PHPMailer#a-simple-example' },
      { label: 'PHPMailer Wiki: Troubleshooting', url: 'https://github.com/PHPMailer/PHPMailer/wiki/Troubleshooting' },
      { label: 'PHPMailer API documentation', url: 'https://phpmailer.github.io/PHPMailer/' },
    ],
    notes: [
      "To enable auth, set `$mail->SMTPAuth = true`, `$mail->Username = 'dev'`, and `$mail->Password = 'dev'`; smtp4dev accepts any credentials by default.",
      "In Docker, set `$mail->Host = 'host.docker.internal'` or the Compose service name `smtp4dev` with `$mail->Port = 25`.",
    ],
  },
  {
    slug: 'laravel',
    name: 'Laravel',
    short: 'Send test emails from Laravel via Symfony Mailer and smtp4dev.',
    metaTitle: 'Test Laravel emails with smtp4dev',
    metaDescription: "Point Laravel's SMTP mailer at smtp4dev's localhost SMTP server on port 2525 with plain SMTP, send a test message, and verify it in the smtp4dev web UI.",
    intro: 'Laravel 13 sends mail through Symfony Mailer, configured by the MAIL_* variables read by config/mail.php. Switching the default mailer from log to smtp and pointing it at localhost:2525 with the plain smtp scheme captures every message in smtp4dev.',
    snippet: {
      language: 'ini',
      label: '.env',
      code: 'MAIL_MAILER=smtp\nMAIL_SCHEME=smtp\nMAIL_HOST=localhost\nMAIL_PORT=2525\nMAIL_USERNAME=dev\nMAIL_PASSWORD=dev\nMAIL_FROM_ADDRESS="dev@example.com"\nMAIL_FROM_NAME="Dev"',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Update .env', text: 'Replace the default `log` mailer values in `.env` with the snippet, then run `php artisan config:clear` if configuration is cached. `MAIL_SCHEME=smtp` selects plain SMTP rather than `smtps`.' },
      {
        title: 'Send from Tinker',
        text: "Run `php artisan tinker`, then execute `Mail::raw('Test email', fn ($message) => $message->to('recipient@example.com')->subject('Hello from smtp4dev'));`. Check `http://localhost:5000` or `curl http://localhost:5000/api/messages`.",
      },
      {
        title: 'Queues and TLS',
        text: "Queued mailables need `php artisan queue:work`, so use `Mail::raw()` or `send()` for an immediate test. To prevent STARTTLS even if smtp4dev advertises it, add `'auto_tls' => false` to the `smtp` mailer array in `config/mail.php`; Laravel passes this Symfony DSN option through.",
      },
    ],
    officialDocs: [
      { label: 'Laravel 13.x: Mail', url: 'https://laravel.com/php/docs/mail' },
      { label: 'Laravel 13.x: config/mail.php', url: 'https://github.com/laravel/laravel/blob/13.x/config/mail.php' },
    ],
    notes: [
      'To skip AUTH, set `MAIL_USERNAME=null` and `MAIL_PASSWORD=null`; leaving `dev`/`dev` also works because smtp4dev accepts any credentials by default.',
      'In Docker, set `MAIL_HOST=host.docker.internal` or the Compose service `smtp4dev` with `MAIL_PORT=25`.',
    ],
  },
  {
    slug: 'symfony-mailer',
    name: 'Symfony Mailer',
    short: 'Send test emails from Symfony with Mailer and smtp4dev.',
    metaTitle: 'Test Symfony Mailer emails with smtp4dev',
    metaDescription: "Set Symfony Mailer's DSN to smtp4dev's localhost SMTP server on port 2525 with automatic TLS disabled, then send a test email and inspect it in the UI.",
    intro: "Symfony Mailer selects its transport from the MAILER_DSN environment variable. An smtp:// DSN pointing at localhost:2525 with auto_tls=false keeps the connection plain and works with smtp4dev's default no-auth configuration.",
    snippet: {
      language: 'ini',
      label: '.env',
      code: 'MAILER_DSN=smtp://dev:dev@localhost:2525?auto_tls=false',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Set the DSN', text: 'Run `composer require symfony/mailer` if needed, add the DSN to `.env`, and clear cached config with `php bin/console cache:clear`.' },
      {
        title: 'Send an Email',
        text: "Inject `Symfony\\Component\\Mailer\\MailerInterface` and call `$mailer->send($email)`, where `$email = (new Email())->from('dev@example.com')->to('recipient@example.com')->subject('Hello from smtp4dev')->text('Test email')` using `Symfony\\Component\\Mime\\Email`.",
      },
      {
        title: 'Verify and check queues',
        text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages`. If `symfony/messenger` is installed, Mailer may send asynchronously by default; run `php bin/console messenger:consume async` or route mail to the `sync` transport.',
      },
    ],
    officialDocs: [
      { label: 'Symfony docs: Sending Emails with Mailer', url: 'https://symfony.com/doc/current/mailer.html' },
      { label: 'Symfony docs: Disabling Automatic TLS', url: 'https://symfony.com/doc/current/mailer.html#disabling-automatic-tls' },
    ],
    notes: [
      "`auto_tls=false` is Symfony's documented switch to stop STARTTLS on `smtp://`. The `dev:dev` credentials are accepted by smtp4dev by default; for unauthenticated sending, use `smtp://localhost:2525?auto_tls=false` instead.",
      'In Docker, use `smtp://dev:dev@host.docker.internal:2525?auto_tls=false`, or the Compose service name `smtp4dev` with port 25.',
    ],
  },
  {
    slug: 'rails-action-mailer',
    name: 'Ruby on Rails Action Mailer',
    short: 'Send test emails from Rails with Action Mailer and smtp4dev.',
    metaTitle: 'Test Rails Action Mailer emails with smtp4dev',
    metaDescription: "Configure Rails Action Mailer for smtp4dev's localhost SMTP server on port 2525 with STARTTLS disabled, then deliver and verify a test email in the web UI.",
    intro: 'Rails Action Mailer hands SMTP delivery to the Mail gem through config.action_mailer.smtp_settings. Set the address to localhost, port to 2525, and enable_starttls: false to deliver over plain SMTP to smtp4dev.',
    snippet: {
      language: 'ruby',
      label: 'config/environments/development.rb',
      code: 'Rails.application.configure do\n  config.action_mailer.delivery_method = :smtp\n  config.action_mailer.perform_deliveries = true\n  config.action_mailer.raise_delivery_errors = true\n  config.action_mailer.smtp_settings = {\n    address: "localhost",\n    port: 2525,\n    domain: "localhost",\n    user_name: "dev",\n    password: "dev",\n    authentication: "plain",\n    enable_starttls: false\n  }\nend',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      {
        title: 'Configure development',
        text: 'Add the settings to `config/environments/development.rb` and restart Rails. `enable_starttls: false` disables STARTTLS; do not set `tls` or `ssl`, which would request implicit TLS.',
      },
      {
        title: 'Create and deliver a test mailer',
        text: "Run `bin/rails generate mailer TestMailer hello`, set its action to `mail(to: 'recipient@example.com', from: 'dev@example.com', subject: 'Hello from smtp4dev', body: 'Test email')`, then run `bin/rails runner 'TestMailer.hello.deliver_now'`.",
      },
      {
        title: 'Verify delivery',
        text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages`. `deliver_now` sends immediately; `deliver_later` requires a running Active Job backend.',
      },
    ],
    officialDocs: [
      { label: 'Rails Guides: Action Mailer Basics', url: 'https://guides.rubyonrails.org/action_mailer_basics.html' },
      { label: 'Rails Guides: Configuring Action Mailer', url: 'https://guides.rubyonrails.org/configuring.html#configuring-action-mailer' },
    ],
    notes: [
      'Omit `user_name`, `password`, and `authentication` to skip AUTH; the `dev`/`dev` values work because smtp4dev accepts any credentials by default.',
      "In Docker, set `address: 'host.docker.internal'` or the Compose service name `smtp4dev` and `port: 25` in `smtp_settings`.",
    ],
  },
  {
    slug: 'spring-boot-mail',
    name: 'Spring Boot with JavaMailSender',
    short: 'Send test emails from Spring Boot with JavaMailSender and smtp4dev.',
    metaTitle: 'Test Spring Boot emails with smtp4dev',
    metaDescription: "Configure Spring Boot's JavaMailSender for smtp4dev's localhost SMTP server on port 2525 with TLS and auth off, then verify the captured test email.",
    intro: 'Spring Boot auto-configures a JavaMailSender when spring.mail.host is set and spring-boot-starter-mail is on the classpath. Point it at localhost:2525 with SMTP auth, STARTTLS, and SSL disabled, then send a SimpleMailMessage.',
    snippet: {
      language: 'java',
      label: 'src/main/java/com/example/mail/MailService.java',
      code: 'package com.example.mail;\n\nimport org.springframework.mail.SimpleMailMessage;\nimport org.springframework.mail.javamail.JavaMailSender;\nimport org.springframework.stereotype.Service;\n\n@Service\npublic class MailService {\n    private final JavaMailSender sender;\n\n    public MailService(JavaMailSender sender) {\n        this.sender = sender;\n    }\n\n    public void sendTest() {\n        SimpleMailMessage message = new SimpleMailMessage();\n        message.setFrom("dev@example.com");\n        message.setTo("recipient@example.com");\n        message.setSubject("Hello from smtp4dev");\n        message.setText("Test email");\n        sender.send(message);\n    }\n}',
    },
    steps: [
      {
        title: 'Start and add the starter',
        text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`). Add `spring-boot-starter-mail` (`org.springframework.boot:spring-boot-starter-mail` in Maven or `implementation \'org.springframework.boot:spring-boot-starter-mail\'` in Gradle).',
      },
      {
        title: 'Configure application.properties',
        text: 'Set `spring.mail.host=localhost`, `spring.mail.port=2525`, `spring.mail.properties[mail.smtp.auth]=false`, `spring.mail.properties[mail.smtp.starttls.enable]=false`, `spring.mail.properties[mail.smtp.starttls.required]=false`, and `spring.mail.properties[mail.smtp.ssl.enable]=false`. Leave `spring.mail.username` and `spring.mail.password` unset so no AUTH is attempted.',
      },
      {
        title: 'Add the sender and trigger it',
        text: 'Add the `MailService` class, expose it through a `@RestController` with `@GetMapping("/send-test")` (or a `CommandLineRunner`), start with `./mvnw spring-boot:run` or `./gradlew bootRun`, and call `http://localhost:8080/send-test`.',
      },
      {
        title: 'Verify delivery',
        text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages`. In Docker, set `spring.mail.host` to `host.docker.internal` or the Compose service name `smtp4dev` and `spring.mail.port=25`.',
      },
    ],
    officialDocs: [
      { label: 'Spring Boot: Sending Email', url: 'https://docs.spring.io/spring-boot/reference/io/email.html' },
      { label: 'Spring Framework: Email', url: 'https://docs.spring.io/spring-framework/reference/integration/email.html' },
      { label: 'Spring Boot: Common Application Properties', url: 'https://docs.spring.io/spring-boot/appendix/application-properties/index.html' },
    ],
    notes: [
      'Setting `spring.mail.host` is what triggers `JavaMailSender` auto-configuration when `spring-boot-starter-mail` is on the classpath.',
      'smtp4dev needs no credentials by default; if your app supplies them, `dev`/`dev` works because any credentials are accepted while `SmtpAllowAnyCredentials` is true.',
    ],
  },
  {
    slug: 'go-net-smtp',
    name: 'Go net/smtp',
    short: 'Send test emails from Go with the standard net/smtp package and smtp4dev.',
    metaTitle: 'Test Go net/smtp emails with smtp4dev',
    metaDescription: "Send a test email from Go's net/smtp package to smtp4dev's localhost SMTP server on port 2525, then inspect the captured message in the web UI.",
    intro: "Go's standard library net/smtp package can send a minimal RFC 822 message without any third-party dependency. smtp.SendMail connects to localhost:2525 with a nil Auth, and smtp4dev's default TLS-off configuration keeps the exchange unencrypted.",
    snippet: {
      language: 'go',
      label: 'main.go',
      code: 'package main\n\nimport (\n\t"log"\n\t"net/smtp"\n)\n\nfunc main() {\n\tmsg := []byte("From: dev@example.com\\r\\n" +\n\t\t"To: recipient@example.com\\r\\n" +\n\t\t"Subject: Hello from smtp4dev\\r\\n" +\n\t\t"\\r\\n" +\n\t\t"Test email\\r\\n")\n\n\terr := smtp.SendMail("localhost:2525", nil, "dev@example.com", []string{"recipient@example.com"}, msg)\n\tif err != nil {\n\t\tlog.Fatal(err)\n\t}\n\tlog.Println("Email sent")\n}',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Run the Go program', text: 'Save the snippet as `main.go` (run `go mod init example.com/mailtest` first if the directory has no `go.mod`) and run `go run .`; there are no external dependencies.' },
      {
        title: 'Understand SendMail',
        text: '`smtp.SendMail` takes the server address, optional `smtp.Auth` (`nil` here), envelope sender, recipients, and CRLF-terminated message bytes. Leave auth nil for smtp4dev; `smtp.PlainAuth` only sends credentials over TLS or to localhost.',
      },
      { title: 'Verify delivery', text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages` to confirm the message arrived.' },
    ],
    officialDocs: [
      { label: 'Go docs: net/smtp', url: 'https://pkg.go.dev/net/smtp' },
      { label: 'Go docs: smtp.SendMail', url: 'https://pkg.go.dev/net/smtp#SendMail' },
    ],
    notes: [
      "`smtp.SendMail` upgrades with STARTTLS when the server advertises it; smtp4dev's default `TlsMode None` does not, so this stays plaintext. To force plaintext even with TLS enabled, use `smtp.Dial` manually and never call `StartTLS`.",
      'In Docker, connect to `host.docker.internal:2525` or `smtp4dev:25` (Compose service name) instead of `localhost:2525`.',
    ],
  },
  {
    slug: 'rust-lettre',
    name: 'Rust lettre',
    short: 'Send test emails from Rust with lettre and smtp4dev.',
    metaTitle: 'Test Rust lettre emails with smtp4dev',
    metaDescription: "Send a test email from Rust with lettre to smtp4dev's localhost SMTP server on port 2525 with TLS off, then verify the captured message in the web UI.",
    intro: 'The lettre crate\'s synchronous SmtpTransport can deliver a message to smtp4dev with no TLS or authentication. SmtpTransport::builder_dangerous("localhost") explicitly defaults to no TLS and no auth, and .port(2525) targets the smtp4dev port.',
    snippet: {
      language: 'rust',
      label: 'src/main.rs',
      code: 'use lettre::message::header::ContentType;\nuse lettre::{Message, SmtpTransport, Transport};\n\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n    let email = Message::builder()\n        .from("dev@example.com".parse()?)\n        .to("recipient@example.com".parse()?)\n        .subject("Hello from smtp4dev")\n        .header(ContentType::TEXT_PLAIN)\n        .body("Test email".to_string())?;\n\n    let mailer = SmtpTransport::builder_dangerous("localhost")\n        .port(2525)\n        .build();\n\n    mailer.send(&email)?;\n    println!("Email sent");\n    Ok(())\n}',
    },
    steps: [
      { title: 'Start smtp4dev on port 2525', text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`) and open `http://localhost:5000`.' },
      { title: 'Add lettre and run', text: 'Run `cargo add lettre`, replace `src/main.rs` with the snippet, and run `cargo run`; this example matches lettre 0.11\'s synchronous API.' },
      {
        title: 'Understand the transport',
        text: '`SmtpTransport::builder_dangerous("localhost")` explicitly selects no TLS and no authentication, with port 25 by default, so `.port(2525)` is required. Do not use `relay` or `starttls_relay` against smtp4dev\'s TLS-off port; both require an encrypted connection.',
      },
      { title: 'Verify delivery', text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages` to confirm the captured message.' },
    ],
    officialDocs: [
      { label: 'lettre crate documentation', url: 'https://docs.rs/lettre/latest/lettre/' },
      { label: 'lettre: SmtpTransport::builder_dangerous', url: 'https://docs.rs/lettre/latest/lettre/transport/smtp/struct.SmtpTransport.html#method.builder_dangerous' },
      { label: 'lettre GitHub repository', url: 'https://github.com/lettre/lettre' },
    ],
    notes: [
      'To send credentials, chain `.credentials(Credentials::new("dev".into(), "dev".into()))` using `lettre::transport::smtp::authentication::Credentials`; smtp4dev accepts any credentials by default.',
      'In Docker, use `SmtpTransport::builder_dangerous("host.docker.internal").port(2525)` or the Compose service name `smtp4dev` with `.port(25)`.',
    ],
  },
  {
    slug: 'elixir-phoenix-swoosh',
    name: 'Elixir/Phoenix with Swoosh SMTP',
    short: "Send test emails from Elixir or Phoenix with Swoosh's SMTP adapter and smtp4dev.",
    metaTitle: 'Test Swoosh SMTP emails with smtp4dev',
    metaDescription: "Configure Swoosh's SMTP adapter for smtp4dev's localhost SMTP server on port 2525 with SSL, STARTTLS, and auth off, then inspect the captured email.",
    intro: 'Swoosh\'s Swoosh.Adapters.SMTP adapter sends through gen_smtp and is configured on your mailer module. Set relay: "localhost", port: 2525, ssl: false, tls: :never, and auth: :never to deliver plaintext test mail to smtp4dev.',
    snippet: {
      language: 'elixir',
      label: 'config/dev.exs',
      code: 'config :my_app, MyApp.Mailer,\n  adapter: Swoosh.Adapters.SMTP,\n  relay: "localhost",\n  port: 2525,\n  ssl: false,\n  tls: :never,\n  auth: :never',
    },
    steps: [
      {
        title: 'Start and add dependencies',
        text: 'Run `smtp4dev --smtpport=2525` (Docker: `docker run --rm -p 5000:80 -p 2525:25 rnwood/smtp4dev`). In `mix.exs`, add `{:swoosh, "~> 1.3"}` if not present and `{:gen_smtp, "~> 1.1"}`, then run `mix deps.get`.',
      },
      {
        title: 'Configure the mailer',
        text: 'Add the snippet to `config/dev.exs`, replacing `:my_app` and `MyApp.Mailer` with your OTP app and mailer module, and define `defmodule MyApp.Mailer do use Swoosh.Mailer, otp_app: :my_app end` if needed.',
      },
      {
        title: 'Send from IEx',
        text: 'Run `iex -S mix`, then `import Swoosh.Email` and evaluate `new() |> from({"Dev", "dev@example.com"}) |> to({"Recipient", "recipient@example.com"}) |> subject("Hello from smtp4dev") |> text_body("Test email") |> MyApp.Mailer.deliver()`. It returns `{:ok, receipt}` on success.',
      },
      { title: 'Verify delivery', text: 'Open `http://localhost:5000` or call `curl http://localhost:5000/api/messages` to inspect the captured message.' },
    ],
    officialDocs: [
      { label: 'Swoosh: Swoosh.Adapters.SMTP', url: 'https://hexdocs.pm/swoosh/Swoosh.Adapters.SMTP.html' },
      { label: 'Swoosh: Swoosh.Email', url: 'https://hexdocs.pm/swoosh/Swoosh.Email.html' },
      { label: 'Swoosh: Swoosh.Mailer', url: 'https://hexdocs.pm/swoosh/Swoosh.Mailer.html' },
    ],
    notes: [
      '`ssl: false`, `tls: :never`, and `auth: :never` are all valid adapter values and keep implicit TLS, STARTTLS, and AUTH off. For auth, use `auth: :always, username: "dev", password: "dev"`; smtp4dev accepts any credentials by default.',
      'In Docker, set `relay: "host.docker.internal"` or the Compose service name `"smtp4dev"` and `port: 25`.',
    ],
  },
];

