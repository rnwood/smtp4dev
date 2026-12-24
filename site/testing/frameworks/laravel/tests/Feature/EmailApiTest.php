<?php

declare(strict_types=1);

namespace Tests\Feature;

use Illuminate\Support\Facades\Config;
use Tests\Support\Smtp4dev;
use Tests\TestCase;

final class EmailApiTest extends TestCase
{
    private const API = 'http://127.0.0.1:5001';

    public function test_asserts_welcome_email_through_the_rest_api(): void
    {
        $this->configureSmtp(2526);

        $process = Smtp4dev::start([
            '--smtpport=2526',
            '--urls=' . self::API,
            '--imapport=0',
            '--pop3port=0',
            '--db=',
            '--nousersettings',
        ])[0];

        try {
            Smtp4dev::waitForPort(2526);
            Smtp4dev::waitForApi(self::API);
            Smtp4dev::apiJson(self::API . '/api/Messages/*', 'DELETE');

            $this->postJson('/welcome', ['name' => 'Grace', 'to' => 'grace@example.com'])
                ->assertStatus(202)
                ->assertJson(['queued' => true]);

            $message = null;
            $deadline = microtime(true) + 10;
            while ($message === null) {
                $listing = Smtp4dev::apiJson(self::API . '/api/Messages?pageSize=50');
                foreach ($listing['results'] as $candidate) {
                    if ($candidate['subject'] === 'Welcome aboard') {
                        $message = $candidate;
                        break;
                    }
                }
                if ($message === null) {
                    $this->assertLessThan($deadline, microtime(true), 'Welcome email was not captured.');
                    usleep(150_000);
                }
            }

            $this->assertStringContainsString('dev@example.com', $message['from']);
            $this->assertContains('grace@example.com', $message['to']);

            $raw = Smtp4dev::apiText(self::API . '/api/Messages/' . $message['id'] . '/raw');
            $this->assertStringContainsString('Subject: Welcome aboard', $raw);
            $this->assertStringContainsString('Hello Grace, your account is ready.', $raw);

            $plain = Smtp4dev::apiText(self::API . '/api/Messages/' . $message['id'] . '/plaintext');
            $this->assertStringContainsString('Hello Grace, your account is ready.', $plain);
        } finally {
            Smtp4dev::stop($process);
        }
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
