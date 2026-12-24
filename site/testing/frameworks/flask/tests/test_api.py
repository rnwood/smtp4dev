import time
import urllib.request

from app import create_app
from conftest import API, API_SMTP_PORT, api_json


def test_asserts_welcome_email_through_the_api(api_server):
    api_json(f"{API}/api/Messages/*", method="DELETE")

    client = create_app(API_SMTP_PORT).test_client()
    response = client.post("/welcome", json={"name": "Grace", "to": "grace@example.com"})
    assert response.status_code == 202

    message = None
    deadline = time.time() + 10
    while message is None:
        listing = api_json(f"{API}/api/Messages?pageSize=50")
        message = next(
            (item for item in listing["results"] if item["subject"] == "Welcome aboard"),
            None,
        )
        if message is None:
            assert time.time() < deadline, "Welcome email was not captured"
            time.sleep(0.15)

    assert message["from"] == "dev@example.com"
    assert "grace@example.com" in message["to"]

    with urllib.request.urlopen(f"{API}/api/Messages/{message['id']}/raw", timeout=10) as response:
        raw = response.read().decode("utf-8")
    assert "Subject: Welcome aboard" in raw
    assert "Hello Grace, your account is ready." in raw

    with urllib.request.urlopen(f"{API}/api/Messages/{message['id']}/plaintext", timeout=10) as response:
        plain = response.read().decode("utf-8")
    assert "Hello Grace, your account is ready." in plain
