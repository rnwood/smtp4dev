#!/usr/bin/env python3
"""Verify that a running smtp4dev instance scores messages with the bundled Rspamd WASM runtime.

Waits for the smtp4dev HTTP API, sends benign and phishing test emails over SMTP, and polls
the message list until both messages have been scored with the Wasmtime-hosted scanner.
"""
import argparse
import json
import smtplib
import sys
import time
import urllib.request
from email.message import EmailMessage

PHISHING_HTML = """<!DOCTYPE html>
<html>
<head><title>Newsletter</title></head>
<body>
  <div class="content">
    <h1>Weekly Newsletter</h1>
    <p>URGENT: Verify your account now!</p>
    <h2>Security Alert</h2>
    <p>Your account has been compromised click here immediately</p>
    <a class="button" href="https://phishing-site.evil/steal-credentials">Verify Now</a>
    <p>Unsubscribe: <a href="https://phishing-site.evil/fake">click here</a></p>
  </div>
</body>
</html>
"""


def get_json(url, timeout=10):
    with urllib.request.urlopen(url, timeout=timeout) as response:
        return json.loads(response.read().decode("utf-8"))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--smtp-host", default="127.0.0.1")
    parser.add_argument("--smtp-port", type=int, default=2525)
    parser.add_argument("--api-base", default="http://127.0.0.1:5080")
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()

    api_base = args.api_base.rstrip("/")
    deadline = time.time() + args.timeout

    last_error = None
    while time.time() < deadline:
        try:
            server = get_json(api_base + "/api/server")
            print("smtp4dev API ready: spamScoringEnabled=%s" % server.get("spamScoringEnabled"), flush=True)
            break
        except Exception as ex:  # noqa: BLE001 - retry until deadline
            last_error = ex
            time.sleep(1)
    else:
        print("Timed out waiting for smtp4dev API at %s: %s" % (api_base, last_error), file=sys.stderr)
        return 1

    stamp = int(time.time() * 1000)
    ham_subject = "WASI Rspamd ham verification %d" % stamp
    ham = EmailMessage()
    ham["Subject"] = ham_subject
    ham["From"] = "sender@example.com"
    ham["To"] = "recipient@example.com"
    ham["Message-ID"] = "<ham-%d@example.com>" % stamp
    ham.set_content("Hello, this is an ordinary test message.\n")

    spam_subject = "WASI Rspamd spam verification %d" % stamp
    spam = EmailMessage()
    spam["Subject"] = spam_subject
    spam["From"] = "notification@example.com"
    spam["To"] = "user@test.com"
    spam["Message-ID"] = "<spam-%d@example.com>" % stamp
    spam.set_content(PHISHING_HTML, subtype="html")

    sent = False
    pending = {ham_subject: "ham", spam_subject: "spam"}
    verified = {}

    while time.time() < deadline:
        try:
            if not sent:
                with smtplib.SMTP(args.smtp_host, args.smtp_port, timeout=15) as smtp:
                    smtp.send_message(ham)
                    smtp.send_message(spam)
                sent = True
                print("sent ham and phishing messages", flush=True)

            result = get_json(
                api_base + "/api/messages?mailboxName=Default&folderName=INBOX&pageSize=50")
            for item in result.get("results", []):
                subject = item.get("subject")
                if subject not in pending:
                    continue
                if item.get("spamScore") is None:
                    print("message %s stored but not yet scored (spamScore is null)" % pending[subject], flush=True)
                    continue
                kind = pending.pop(subject)
                summary = {
                    "kind": kind,
                    "subject": subject,
                    "spamScore": item.get("spamScore"),
                    "spamThreshold": item.get("spamThreshold"),
                    "isSpam": item.get("isSpam"),
                    "spamAction": item.get("spamAction"),
                    "spamRules": item.get("spamRules"),
                    "spamSymbols": item.get("spamSymbols"),
                }
                print("SCORING_VERIFIED " + json.dumps(summary), flush=True)
                if kind == "ham":
                    if item.get("isSpam") is not False:
                        raise AssertionError("benign message was classified as spam")
                else:
                    if item.get("isSpam") is not True or not item.get("spamRules") or not item.get("spamSymbols"):
                        raise AssertionError("phishing message was not classified as spam")
                verified[kind] = summary

            if len(verified) == 2:
                return 0
        except AssertionError:
            raise
        except Exception as ex:  # noqa: BLE001 - retry until deadline
            last_error = ex
        time.sleep(1)

    print("Timed out waiting for scored messages: %s" % last_error, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
