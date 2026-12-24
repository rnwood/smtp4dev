<?php

declare(strict_types=1);

namespace MailDemo;

use PHPMailer\PHPMailer\PHPMailer;

final class WelcomeMailer
{
    public static function send(string $to, string $name = 'friend', int $smtpPort = 2525): void
    {
        $mail = new PHPMailer(true);
        $mail->isSMTP();
        $mail->Host = '127.0.0.1';
        $mail->Port = $smtpPort;
        $mail->SMTPAuth = false;
        $mail->SMTPSecure = '';
        $mail->SMTPAutoTLS = false;
        $mail->CharSet = 'UTF-8';
        $mail->setFrom('dev@example.com');
        $mail->addAddress($to);
        $mail->Subject = 'Welcome aboard';
        $mail->Body = "Hello {$name}, your account is ready.";
        $mail->send();
    }
}
