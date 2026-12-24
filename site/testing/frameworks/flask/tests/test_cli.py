from app import create_app
from conftest import CLI_SMTP_PORT

BEGIN = "--- BEGIN SMTP4DEV MESSAGE ---"
END = "--- END SMTP4DEV MESSAGE ---"


def test_captures_welcome_email_from_cli_stdout(cli_server):
    client = create_app(CLI_SMTP_PORT).test_client()
    response = client.post("/welcome", json={"name": "Ada", "to": "ada@example.com"})
    assert response.status_code == 202

    stdout, _ = cli_server.communicate(timeout=15)
    assert cli_server.returncode == 0

    output = stdout.decode("utf-8")
    raw = output.split(BEGIN, 1)[1].split(END, 1)[0].strip()
    assert "To: ada@example.com" in raw
    assert "Subject: Welcome aboard" in raw
    assert "Hello Ada, your account is ready." in raw
