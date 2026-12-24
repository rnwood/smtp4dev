from email import policy
from email.parser import BytesParser

from fastapi.testclient import TestClient

from app import create_app
from conftest import CLI_SMTP_PORT

BEGIN = b"--- BEGIN SMTP4DEV MESSAGE ---"
END = b"--- END SMTP4DEV MESSAGE ---"


def test_captures_welcome_email_from_cli_stdout(cli_server):
    client = TestClient(create_app(CLI_SMTP_PORT))
    response = client.post("/welcome", json={"name": "Ada", "to": "ada@example.com"})
    assert response.status_code == 202

    stdout, _ = cli_server.communicate(timeout=15)
    assert cli_server.returncode == 0

    raw = stdout.split(BEGIN, 1)[1].split(END, 1)[0].strip()
    message = BytesParser(policy=policy.default).parsebytes(raw)

    assert message["Subject"] == "Welcome aboard"
    assert "ada@example.com" in str(message["To"])
    assert "Hello Ada, your account is ready." in message.get_body(preferencelist=("plain",)).get_content()
