use maildemo::send_welcome;
use serde_json::Value;
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const API: &str = "http://127.0.0.1:5001";

struct ProcessGuard(Child);

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for_port(port: u16) {
    let address: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok() {
            return;
        }
        sleep(Duration::from_millis(100));
    }
    panic!("port {port} did not open");
}

fn wait_for_api() {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Ok(response) = ureq::get(&format!("{API}/api/Messages?pageSize=50")).call() {
            if response.status() == 200 {
                return;
            }
        }
        assert!(Instant::now() < deadline, "smtp4dev API did not become ready");
        sleep(Duration::from_millis(150));
    }
}

#[test]
fn asserts_welcome_email_through_rest_api() {
    let bin = std::env::var("SMTP4DEV_BIN").unwrap_or_else(|_| "smtp4dev".to_string());
    let _smtp4dev = ProcessGuard(
        Command::new(bin)
            .args([
                "--smtpport=2526",
                "--urls=http://127.0.0.1:5001",
                "--imapport=0",
                "--pop3port=0",
                "--db=",
                "--nousersettings",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start smtp4dev"),
    );

    wait_for_port(2526);
    wait_for_api();
    ureq::delete(&format!("{API}/api/Messages/*"))
        .call()
        .expect("clear captured messages");

    send_welcome("grace@example.com", "Grace", 2526).expect("send welcome email");

    let deadline = Instant::now() + Duration::from_secs(10);
    let message: Value = loop {
        let listing: Value = ureq::get(&format!("{API}/api/Messages?pageSize=50"))
            .call()
            .expect("list messages")
            .into_json()
            .expect("decode message list");

        if let Some(found) = listing["results"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["subject"] == "Welcome aboard"))
        {
            break found.clone();
        }

        assert!(Instant::now() < deadline, "welcome email was not captured");
        sleep(Duration::from_millis(150));
    };

    assert_eq!(message["from"], "dev@example.com");
    assert!(message["to"]
        .as_array()
        .expect("to array")
        .iter()
        .any(|value| value == "grace@example.com"));
    let id = message["id"].as_str().expect("message id");

    let raw = ureq::get(&format!("{API}/api/Messages/{id}/raw"))
        .call()
        .expect("raw message")
        .into_string()
        .expect("raw text");
    assert!(raw.contains("Subject: Welcome aboard"));
    assert!(raw.contains("Hello Grace, your account is ready."));

    let plain = ureq::get(&format!("{API}/api/Messages/{id}/plaintext"))
        .call()
        .expect("plaintext body")
        .into_string()
        .expect("plaintext text");
    assert!(plain.contains("Hello Grace, your account is ready."));
}
