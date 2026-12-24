use maildemo::send_welcome;
use std::io::Read;
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

const BEGIN: &str = "--- BEGIN SMTP4DEV MESSAGE ---";
const END: &str = "--- END SMTP4DEV MESSAGE ---";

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

#[test]
fn captures_welcome_email_from_cli_stdout() {
    let bin = std::env::var("SMTP4DEV_BIN").unwrap_or_else(|_| "smtp4dev".to_string());
    let mut smtp4dev = ProcessGuard(
        Command::new(bin)
            .args([
                "--delivertostdout=*",
                "--exitafter=1",
                "--smtpport=2525",
                "--imapport=0",
                "--pop3port=0",
                "--db=",
                "--nousersettings",
                "--urls=http://127.0.0.1:0",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start smtp4dev"),
    );

    wait_for_port(2525);
    send_welcome("ada@example.com", "Ada", 2525).expect("send welcome email");

    let status = smtp4dev
        .0
        .wait_timeout(Duration::from_secs(15))
        .expect("wait for smtp4dev")
        .expect("smtp4dev did not exit");
    assert!(status.success(), "smtp4dev exited with {status}");

    let mut stdout = String::new();
    smtp4dev
        .0
        .stdout
        .take()
        .expect("captured stdout")
        .read_to_string(&mut stdout)
        .expect("read stdout");

    let raw = stdout
        .split_once(BEGIN)
        .expect("begin marker")
        .1
        .split_once(END)
        .expect("end marker")
        .0
        .trim();

    assert!(raw.contains("To: ada@example.com"), "missing To header:\n{raw}");
    assert!(raw.contains("Subject: Welcome aboard"), "missing Subject header:\n{raw}");
    assert!(raw.contains("Hello Ada, your account is ready."), "missing body:\n{raw}");
}
