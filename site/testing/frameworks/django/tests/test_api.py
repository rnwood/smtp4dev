import json
import time
import urllib.request

from django.test import Client, override_settings

from conftest import API, API_SMTP_PORT, api_json
from maildemo.settings import smtp_mailers


@override_settings(MAILERS=smtp_mailers(API_SMTP_PORT))
def test_asserts_welcome_email_through_the_api(api_server):
    api_json(f"{API}/api/Messages/*", method="DELETE")

    response = Client().post(
        "/welcome",
        data=json.dumps({"name": "Grace", "to": "grace@example.com"}),
        content_type="application/json",
    )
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

    with urllib.request.urlopen(f"{API}/api/Messages/{message['id']}/raw", timeout=10) as resp:
        raw = resp.read().decode("utf-8")
    assert "Subject: Welcome aboard" in raw
    assert "Hello Grace, your account is ready." in raw

    with urllib.request.urlopen(f"{API}/api/Messages/{message['id']}/plaintext", timeout=10) as resp:
        plain = resp.read().decode("utf-8")
    assert "Hello Grace, your account is ready." in plain
