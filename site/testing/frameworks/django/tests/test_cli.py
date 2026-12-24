import json

from django.test import Client, override_settings

from conftest import CLI_SMTP_PORT
from maildemo.settings import smtp_mailers

BEGIN = "--- BEGIN SMTP4DEV MESSAGE ---"
END = "--- END SMTP4DEV MESSAGE ---"


@override_settings(MAILERS=smtp_mailers(CLI_SMTP_PORT))
def test_captures_welcome_email_from_cli_stdout(cli_server):
    response = Client().post(
        "/welcome",
        data=json.dumps({"name": "Ada", "to": "ada@example.com"}),
        content_type="application/json",
    )
    assert response.status_code == 202

    stdout, _ = cli_server.communicate(timeout=15)
    assert cli_server.returncode == 0

    output = stdout.decode("utf-8")
    raw = output.split(BEGIN, 1)[1].split(END, 1)[0].strip()
    assert "To: ada@example.com" in raw
    assert "Subject: Welcome aboard" in raw
    assert "Hello Ada, your account is ready." in raw
