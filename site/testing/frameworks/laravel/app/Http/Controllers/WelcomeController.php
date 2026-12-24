<?php

declare(strict_types=1);

namespace App\Http\Controllers;

use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Mail;

final class WelcomeController
{
    public function __invoke(Request $request): JsonResponse
    {
        $name = (string) $request->input('name', 'friend');
        $to = (string) $request->input('to', 'user@example.com');

        Mail::raw("Hello {$name}, your account is ready.", function ($message) use ($to): void {
            $message->from('dev@example.com')
                ->to($to)
                ->subject('Welcome aboard');
        });

        return response()->json(['queued' => true], 202);
    }
}
