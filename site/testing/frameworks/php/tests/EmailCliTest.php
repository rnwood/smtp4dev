<?php

declare(strict_types=1);

namespace MailDemo\Tests;

use MailDemo\WelcomeMailer;
use PHPUnit\Framework\TestCase;

final class EmailCliTest extends TestCase
{
    public function test_captures_welcome_email_from_cli_stdout(): void
    {
        [$process, $pipes] = Smtp4dev::start([
            '--delivertostdout=*',
            '--exitafter=1',
            '--smtpport=2525',
            '--imapport=0',
            '--pop3port=0',
            '--db=',
            '--nousersettings',
            '--urls=http://127.0.0.1:0',
        ]);

        try {
            Smtp4dev::waitForPort(2525);
            WelcomeMailer::send('ada@example.com', 'Ada', 2525);
            [$stdout, $exitCode] = Smtp4dev::waitForCliOutput($process, $pipes);
        } finally {
            Smtp4dev::stop($process);
        }

        $this->assertSame(0, $exitCode, $stdout);
        $this->assertStringContainsString('--- BEGIN SMTP4DEV MESSAGE ---', $stdout);
        $raw = explode('--- BEGIN SMTP4DEV MESSAGE ---', $stdout, 2)[1];
        $raw = explode('--- END SMTP4DEV MESSAGE ---', $raw, 2)[0];

        $this->assertStringContainsString('To: ada@example.com', $raw);
        $this->assertStringContainsString('Subject: Welcome aboard', $raw);
        $this->assertStringContainsString('Hello Ada, your account is ready.', $raw);
    }
}
