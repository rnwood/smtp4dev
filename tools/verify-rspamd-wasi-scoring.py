#!/usr/bin/env python3
"""Verify that a running smtp4dev instance scores messages with the bundled Rspamd WASM runtime.

Waits for the smtp4dev HTTP API, sends benign and spam test emails over SMTP, and polls
the message list until both messages have been scored with the Wasmtime-hosted scanner.
"""
import argparse
import json
import smtplib
import sys
import time
import urllib.request
from email.message import EmailMessage

SPAM_TEXT = """Dear Friend,

Compliments of the season. I am contacting you with utmost confidence
regarding this money transfer opportunity that will be of mutual benefit
to both of us.

My name is Prince John Doe, director of the Central Bank of Nigeria.
I am writing to you concerning the total sum of Twenty-Five Million
United States Dollars ($25,000,000 USD) that belongs to a foreigner
who died in a plane crash.

As the beneficiary of this vast fortune, I need your honest cooperation
to claim this money. The Government of Nigeria has approved this transfer
to a foreign account, and you have been selected as a business partner
to assist in this confidential transaction.

This is a risk-free business proposal, and I can furnish you with
all vital documents to prove the legitimacy of this transaction.
Your private email and contact details are needed to proceed immediately.

Please respond urgently through my private lawyer, as this requires
your immediate attention. God gives everyone a second chance, and this
is yours.

Yours faithfully,
Prince John Doe
Director, Bank of Nigeria

Note: This is 100% safe and no risk is involved.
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
    ham["Date"] = "Thu, 24 Dec 2026 09:00:00 +0000"
    ham["Message-ID"] = "<ham-%d@example.com>" % stamp
    ham.set_content("Hello, this is an ordinary test message.\n")

    spam_subject = "URGENT BUSINESS ASSISTANCE NEEDED %d" % stamp
    spam = EmailMessage()
    spam["Subject"] = spam_subject
    spam["From"] = "Prince John Doe <prince@nigeria-bank.com>"
    spam["To"] = "recipient@example.com"
    spam["Date"] = "Thu, 26 Oct 2023 10:30:00 +0000"
    spam["Message-ID"] = "<spam-%d@example.com>" % stamp
    spam.set_content(SPAM_TEXT)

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
                print("sent ham and spam messages", flush=True)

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
                        raise AssertionError("spam message was not classified as spam")
                    if item.get("spamAction") not in ("add header", "rewrite subject", "reject", "soft reject"):
                        raise AssertionError("spam message did not trigger a spam action: %r" % item.get("spamAction"))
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
