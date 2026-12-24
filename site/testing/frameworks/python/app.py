import smtplib
from email.message import EmailMessage


def send_welcome(to: str, name: str = "friend", smtp_port: int = 2525) -> None:
    """Send the welcome email used by the example integration tests."""
    message = EmailMessage()
    message["From"] = "dev@example.com"
    message["To"] = to
    message["Subject"] = "Welcome aboard"
    message.set_content(f"Hello {name}, your account is ready.")

    with smtplib.SMTP("127.0.0.1", smtp_port, timeout=10) as smtp:
        smtp.send_message(message)
