<?php

declare(strict_types=1);

namespace App\Tests;

use App\Tests\Support\Smtp4dev;
use Symfony\Bundle\FrameworkBundle\Test\WebTestCase;

final class EmailCliTest extends WebTestCase
{
    public function test_captures_welcome_email_from_cli_stdout(): void
    {
        $this->useMailerDsn(2525);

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
            $client = static::createClient();
            $client->request(
                'POST',
                '/welcome',
                [],
                [],
                ['CONTENT_TYPE' => 'application/json'],
                json_encode(['name' => 'Ada', 'to' => 'ada@example.com'], JSON_THROW_ON_ERROR),
            );
            $this->assertResponseStatusCodeSame(202);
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

    private function useMailerDsn(int $port): void
    {
        $dsn = "smtp://127.0.0.1:{$port}?auto_tls=false";
        putenv("MAILER_DSN={$dsn}");
        $_ENV['MAILER_DSN'] = $dsn;
        $_SERVER['MAILER_DSN'] = $dsn;
    }
}
