import json
import os
import socket
import subprocess
import time
import urllib.request

import pytest

BIN = os.environ.get("SMTP4DEV_BIN", "smtp4dev")
CLI_SMTP_PORT = 2525
API_SMTP_PORT = 2526
API_HTTP_PORT = 5001
API = f"http://127.0.0.1:{API_HTTP_PORT}"


def wait_for_port(port: int, timeout: float = 15.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.5):
                return
        except OSError:
            time.sleep(0.1)
    raise TimeoutError(f"Port {port} did not open")


def stop(proc: subprocess.Popen) -> None:
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


@pytest.fixture
def cli_server():
    proc = subprocess.Popen(
        [
            BIN,
            "--delivertostdout=*",
            "--exitafter=1",
            f"--smtpport={CLI_SMTP_PORT}",
            "--imapport=0",
            "--pop3port=0",
            "--db=",
            "--nousersettings",
            "--urls=http://127.0.0.1:0",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    wait_for_port(CLI_SMTP_PORT)
    yield proc
    stop(proc)


@pytest.fixture
def api_server():
    proc = subprocess.Popen(
        [
            BIN,
            f"--smtpport={API_SMTP_PORT}",
            f"--urls={API}",
            "--imapport=0",
            "--pop3port=0",
            "--db=",
            "--nousersettings",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    deadline = time.time() + 15
    while True:
        try:
            with urllib.request.urlopen(f"{API}/api/Messages?pageSize=50", timeout=1) as response:
                if response.status == 200:
                    break
        except OSError:
            if time.time() > deadline:
                stop(proc)
                raise TimeoutError("smtp4dev API did not become ready")
            time.sleep(0.15)
    yield API
    stop(proc)


def api_json(url: str, method: str = "GET") -> dict:
    request = urllib.request.Request(url, method=method)
    with urllib.request.urlopen(request, timeout=10) as response:
        body = response.read()
        return json.loads(body) if body else {}
