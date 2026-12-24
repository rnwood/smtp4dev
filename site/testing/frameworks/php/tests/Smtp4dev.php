<?php

declare(strict_types=1);

namespace MailDemo\Tests;

use RuntimeException;
use Throwable;

final class Smtp4dev
{
    public static function binary(): string
    {
        $bin = getenv('SMTP4DEV_BIN');
        return $bin !== false && $bin !== '' ? $bin : 'smtp4dev';
    }

    /**
     * @param list<string> $args
     * @return array{0: resource, 1: array<int, resource>}
     */
    public static function start(array $args): array
    {
        $command = array_merge([self::binary()], $args);
        $nullDevice = PHP_OS_FAMILY === 'Windows' ? 'NUL' : '/dev/null';
        $descriptors = [
            0 => ['pipe', 'r'],
            1 => ['pipe', 'w'],
            2 => ['file', $nullDevice, 'w'],
        ];

        $process = proc_open($command, $descriptors, $pipes);
        if (!is_resource($process)) {
            throw new RuntimeException('Unable to start smtp4dev.');
        }
        fclose($pipes[0]);

        return [$process, $pipes];
    }

    public static function waitForPort(int $port, float $timeout = 15.0): void
    {
        $deadline = microtime(true) + $timeout;
        while (microtime(true) < $deadline) {
            $socket = @fsockopen('127.0.0.1', $port, $errno, $error, 0.3);
            if (is_resource($socket)) {
                fclose($socket);
                return;
            }
            usleep(100_000);
        }

        throw new RuntimeException("Port {$port} did not open within {$timeout}s.");
    }

    public static function waitForApi(string $api, float $timeout = 15.0): void
    {
        $deadline = microtime(true) + $timeout;
        while (microtime(true) < $deadline) {
            try {
                $response = self::request($api . '/api/Messages?pageSize=50');
                if ($response['status'] === 200) {
                    return;
                }
            } catch (Throwable) {
                // smtp4dev has not started listening yet.
            }
            usleep(150_000);
        }

        throw new RuntimeException('smtp4dev API did not become ready.');
    }

    /**
     * Read stdout until smtp4dev exits (used with --delivertostdout and --exitafter=1).
     *
     * @param resource $process
     * @param array<int, resource> $pipes
     * @return array{0: string, 1: int}
     */
    public static function waitForCliOutput($process, array $pipes, float $timeout = 15.0): array
    {
        stream_set_blocking($pipes[1], false);
        $output = '';
        $exitCode = -1;
        $deadline = microtime(true) + $timeout;

        while (true) {
            $chunk = stream_get_contents($pipes[1]);
            if (is_string($chunk)) {
                $output .= $chunk;
            }

            $status = proc_get_status($process);
            if (!$status['running']) {
                $exitCode = $status['exitcode'];
                break;
            }

            if (microtime(true) > $deadline) {
                proc_terminate($process);
                throw new RuntimeException('smtp4dev did not exit in time.');
            }
            usleep(50_000);
        }

        $output .= (string) stream_get_contents($pipes[1]);
        fclose($pipes[1]);
        proc_close($process);

        return [$output, $exitCode];
    }

    /** @param resource $process */
    public static function stop($process): void
    {
        if (!is_resource($process)) {
            return;
        }
        $status = proc_get_status($process);
        if ($status['running']) {
            proc_terminate($process);
            $deadline = microtime(true) + 5;
            while (proc_get_status($process)['running'] && microtime(true) < $deadline) {
                usleep(50_000);
            }
        }
        proc_close($process);
    }

    /** @return array<string, mixed> */
    public static function apiJson(string $url, string $method = 'GET'): array
    {
        $response = self::request($url, $method);
        if ($response['status'] < 200 || $response['status'] >= 300) {
            throw new RuntimeException("{$method} {$url} returned HTTP {$response['status']}");
        }
        return $response['body'] === ''
            ? []
            : json_decode($response['body'], true, 512, JSON_THROW_ON_ERROR);
    }

    public static function apiText(string $url): string
    {
        $response = self::request($url);
        if ($response['status'] !== 200) {
            throw new RuntimeException("GET {$url} returned HTTP {$response['status']}");
        }
        return $response['body'];
    }

    /** @return array{status: int, body: string} */
    private static function request(string $url, string $method = 'GET'): array
    {
        $context = stream_context_create([
            'http' => [
                'method' => $method,
                'ignore_errors' => true,
                'timeout' => 10,
            ],
        ]);
        $body = @file_get_contents($url, false, $context);
        if ($body === false) {
            throw new RuntimeException("Request to {$url} failed.");
        }
        $headers = $http_response_header ?? [];
        if (!isset($headers[0]) || !preg_match('#\s(\d{3})\s#', $headers[0], $match)) {
            throw new RuntimeException("No HTTP status for {$url}.");
        }
        return ['status' => (int) $match[1], 'body' => $body];
    }
}
