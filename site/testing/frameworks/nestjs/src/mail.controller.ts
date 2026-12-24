import { Body, Controller, HttpCode, Post } from '@nestjs/common';
import { MailerService } from '@nestjs-modules/mailer';

@Controller('welcome')
export class MailController {
  constructor(private readonly mailer: MailerService) {}

  @Post()
  @HttpCode(202)
  async welcome(@Body() body: { name?: string; to?: string }) {
    const name = body?.name ?? 'friend';
    const to = body?.to ?? 'user@example.com';

    await this.mailer.sendMail({
      from: 'dev@example.com',
      to,
      subject: 'Welcome aboard',
      text: `Hello ${name}, your account is ready.`,
    });

    return { queued: true };
  }
}
