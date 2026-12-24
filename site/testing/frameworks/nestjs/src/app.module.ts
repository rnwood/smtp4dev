import { Module } from '@nestjs/common';
import { MailerModule } from '@nestjs-modules/mailer';
import { MailController } from './mail.controller';

@Module({
  imports: [
    MailerModule.forRootAsync({
      useFactory: () => ({
        transport: {
          host: '127.0.0.1',
          port: Number(process.env.SMTP_PORT ?? 2525),
          secure: false,
          ignoreTLS: true,
        },
        defaults: { from: 'dev@example.com' },
      }),
    }),
  ],
  controllers: [MailController],
})
export class AppModule {}
