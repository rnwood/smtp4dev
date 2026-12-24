from app import send_welcome
from conftest import CLI_SMTP_PORT

BEGIN = "--- BEGIN SMTP4DEV MESSAGE ---"
END = "--- END SMTP4DEV MESSAGE ---"


def test_captures_welcome_email_from_cli_stdout(cli_server):
    send_welcome("ada@example.com", "Ada", smtp_port=CLI_SMTP_PORT)

    stdout, _ = cli_server.communicate(timeout=15)
    assert cli_server.returncode == 0

    output = stdout.decode("utf-8")
    raw = output.split(BEGIN, 1)[1].split(END, 1)[0].strip()
    assert "To: ada@example.com" in raw
    assert "Subject: Welcome aboard" in raw
    assert "Hello Ada, your account is ready." in raw
