<?php

declare(strict_types=1);

namespace App\Tests;

use App\Tests\Support\Smtp4dev;
use Symfony\Bundle\FrameworkBundle\Test\WebTestCase;
use Symfony\Component\HttpClient\HttpClient;

final class EmailApiTest extends WebTestCase
{
    private const API = 'http://127.0.0.1:5001';

    public function test_asserts_welcome_email_through_the_rest_api(): void
    {
        $this->useMailerDsn(2526);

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
            $http = HttpClient::create();
            $this->assertSame(200, $http->request('DELETE', self::API . '/api/Messages/*')->getStatusCode());

            $client = static::createClient();
            $client->request(
                'POST',
                '/welcome',
                [],
                [],
                ['CONTENT_TYPE' => 'application/json'],
                json_encode(['name' => 'Grace', 'to' => 'grace@example.com'], JSON_THROW_ON_ERROR),
            );
            $this->assertResponseStatusCodeSame(202);

            $message = null;
            $deadline = microtime(true) + 10;
            while ($message === null) {
                $listing = $http->request('GET', self::API . '/api/Messages?pageSize=50')->toArray();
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

            $raw = $http->request('GET', self::API . '/api/Messages/' . $message['id'] . '/raw')->getContent();
            $this->assertStringContainsString('Subject: Welcome aboard', $raw);
            $this->assertStringContainsString('Hello Grace, your account is ready.', $raw);

            $plain = $http->request('GET', self::API . '/api/Messages/' . $message['id'] . '/plaintext')->getContent();
            $this->assertStringContainsString('Hello Grace, your account is ready.', $plain);
        } finally {
            Smtp4dev::stop($process);
        }
    }

    private function useMailerDsn(int $port): void
    {
        $dsn = "smtp://127.0.0.1:{$port}?auto_tls=false";
        putenv("MAILER_DSN={$dsn}");
        $_ENV['MAILER_DSN'] = $dsn;
        $_SERVER['MAILER_DSN'] = $dsn;
    }
}
