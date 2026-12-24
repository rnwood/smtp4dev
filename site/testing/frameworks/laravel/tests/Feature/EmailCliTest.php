<?php

declare(strict_types=1);

namespace Tests\Feature;

use Illuminate\Support\Facades\Config;
use Tests\Support\Smtp4dev;
use Tests\TestCase;

final class EmailCliTest extends TestCase
{
    public function test_captures_welcome_email_from_cli_stdout(): void
    {
        $this->configureSmtp(2525);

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
            $this->postJson('/welcome', ['name' => 'Ada', 'to' => 'ada@example.com'])
                ->assertStatus(202)
                ->assertJson(['queued' => true]);
            [$stdout, $exitCode] = Smtp4dev::waitForCliOutput($process, $pipes);
        } finally {
            Smtp4dev::stop($process);
        }

        $this->assertSame(0, $exitCode, $stdout);
        $raw = explode('--- BEGIN SMTP4DEV MESSAGE ---', $stdout, 2)[1];
        $raw = explode('--- END SMTP4DEV MESSAGE ---', $raw, 2)[0];

        $this->assertStringContainsString('To: ada@example.com', $raw);
        $this->assertStringContainsString('Subject: Welcome aboard', $raw);
        $this->assertStringContainsString('Hello Ada, your account is ready.', $raw);
    }

    private function configureSmtp(int $port): void
    {
        Config::set('mail.default', 'smtp');
        Config::set('mail.mailers.smtp.transport', 'smtp');
        Config::set('mail.mailers.smtp.scheme', 'smtp');
        Config::set('mail.mailers.smtp.host', '127.0.0.1');
        Config::set('mail.mailers.smtp.port', $port);
        Config::set('mail.mailers.smtp.username', null);
        Config::set('mail.mailers.smtp.password', null);
        Config::set('mail.from.address', 'dev@example.com');
    }
}
