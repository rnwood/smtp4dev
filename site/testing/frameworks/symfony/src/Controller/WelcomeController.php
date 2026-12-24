<?php

declare(strict_types=1);

namespace App\Controller;

use Symfony\Bundle\FrameworkBundle\Controller\AbstractController;
use Symfony\Component\HttpFoundation\JsonResponse;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\Mailer\MailerInterface;
use Symfony\Component\Mime\Email;
use Symfony\Component\Routing\Attribute\Route;

final class WelcomeController extends AbstractController
{
    public function __construct(private readonly MailerInterface $mailer)
    {
    }

    #[Route('/welcome', name: 'welcome', methods: ['POST'])]
    public function __invoke(Request $request): JsonResponse
    {
        $payload = $request->toArray();
        $name = (string) ($payload['name'] ?? 'friend');
        $to = (string) ($payload['to'] ?? 'user@example.com');

        $email = (new Email())
            ->from('dev@example.com')
            ->to($to)
            ->subject('Welcome aboard')
            ->text("Hello {$name}, your account is ready.");

        $this->mailer->send($email);

        return $this->json(['queued' => true], 202);
    }
}
