#!/usr/bin/env python3
"""Sends three fixed raw SMTP messages (identical bytes) to one or more SMTP ports.

Fixed MIME boundaries make raw/download/detail comparisons byte-for-byte reproducible.
Usage: python seed_messages.py 2601 2602
"""
import smtplib
import sys


def build_messages():
    plain = (
        "Hi Bob,\r\n\r\n"
        "This is a normal test email for the smtp4dev parity test. Their going to the store. I could of finished it.\r\n\r\n"
        "Thanks,\r\nAlice"
    )
    html = (
        '<html><body><h1>Quarterly project update</h1><p>Hi Bob,</p>'
        '<p>This is a normal test email for the smtp4dev parity test. Their going to the store. I could of finished it.</p>'
        '<img src="cid:logo123" alt="logo"><table><tr><td>Unclosed table cell</td></tr></table></body></html>'
    )
    alt_boundary = "===============FIXEDALT0000000001=="
    rel_boundary = "===============FIXEDREL0000000002=="
    quarterly = (
        "From: Alice Example <alice@example.com>\r\n"
        "To: bob@example.com\r\n"
        "Subject: Quarterly project update\r\n"
        "MIME-Version: 1.0\r\n"
        f'Content-Type: multipart/alternative; boundary="{alt_boundary}"\r\n'
        "\r\n"
        f"--{alt_boundary}\r\n"
        'Content-Type: text/plain; charset="utf-8"\r\n'
        "Content-Transfer-Encoding: 7bit\r\n"
        "\r\n"
        f"{plain}\r\n"
        f"--{alt_boundary}\r\n"
        f'Content-Type: multipart/related; boundary="{rel_boundary}"\r\n'
        "\r\n"
        f"--{rel_boundary}\r\n"
        'Content-Type: text/html; charset="utf-8"\r\n'
        "Content-Transfer-Encoding: 7bit\r\n"
        "\r\n"
        f"{html}\r\n"
        f"--{rel_boundary}\r\n"
        'Content-Type: image/png; name="logo.png"\r\n'
        "Content-Transfer-Encoding: base64\r\n"
        'Content-Disposition: inline; filename="logo.png"\r\n'
        "Content-ID: <logo123>\r\n"
        "MIME-Version: 1.0\r\n"
        "\r\n"
        "UE5HREFUQQ==\r\n"
        f"--{rel_boundary}--\r\n"
        f"--{alt_boundary}--\r\n"
    )
    win = (
        "From: Newsletter <news@promo.example>\r\n"
        "To: bob@example.com\r\n"
        "Subject: WIN BIG MONEY NOW!!!\r\n"
        "MIME-Version: 1.0\r\n"
        'Content-Type: text/plain; charset="utf-8"\r\n'
        "Content-Transfer-Encoding: 7bit\r\n"
        "\r\n"
        "Congratulations! You have won a prize. Click now to claim your free money and cheap viagra offer. Act now!\r\n"
    )
    eml = (
        "From: Carol <carol@example.org>\r\n"
        "To: bob@example.com\r\n"
        "Subject: EML import sample\r\n"
        "MIME-Version: 1.0\r\n"
        'Content-Type: text/html; charset="utf-8"\r\n'
        "Content-Transfer-Encoding: 7bit\r\n"
        "\r\n"
        "<html><body><p>Imported message preview</p></body></html>\r\n"
    )
    return [quarterly, win, eml]


def send_all(ports):
    messages = build_messages()
    for port in ports:
        for raw in messages:
            s = smtplib.SMTP("127.0.0.1", port, timeout=20)
            s.sendmail("alice@example.com", ["bob@example.com"], raw.encode("utf-8"))
            s.quit()


if __name__ == "__main__":
    ports = [int(p) for p in sys.argv[1:]] or [2601, 2602]
    send_all(ports)
    print(f"sent {len(build_messages())} fixed messages to ports {ports}")
