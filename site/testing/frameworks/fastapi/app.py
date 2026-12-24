from fastapi import FastAPI
from fastapi_mail import ConnectionConfig, FastMail, MessageSchema, MessageType
from pydantic import BaseModel


class WelcomeRequest(BaseModel):
    name: str = "friend"
    to: str = "user@example.com"


def create_app(smtp_port: int = 2525) -> FastAPI:
    config = ConnectionConfig(
        MAIL_USERNAME="dev",
        MAIL_PASSWORD="dev",
        MAIL_FROM="dev@example.com",
        MAIL_FROM_NAME="MailDemo",
        MAIL_SERVER="127.0.0.1",
        MAIL_PORT=smtp_port,
        MAIL_STARTTLS=False,
        MAIL_SSL_TLS=False,
        USE_CREDENTIALS=False,
        VALIDATE_CERTS=False,
        SUPPRESS_SEND=False,
    )
    mailer = FastMail(config)
    app = FastAPI()

    @app.post("/welcome", status_code=202)
    async def welcome(payload: WelcomeRequest):
        await mailer.send_message(
            MessageSchema(
                subject="Welcome aboard",
                recipients=[payload.to],
                body=f"Hello {payload.name}, your account is ready.",
                subtype=MessageType.plain,
            )
        )
        return {"queued": True}

    return app
