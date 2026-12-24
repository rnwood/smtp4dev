use lettre::message::header::ContentType;
use lettre::transport::smtp::Error as SmtpError;
use lettre::{Message, SmtpTransport, Transport};

/// Send the welcome email used by the example integration tests.
pub fn send_welcome(to: &str, name: &str, smtp_port: u16) -> Result<(), SmtpError> {
    let email = Message::builder()
        .from("dev@example.com".parse().expect("valid sender"))
        .to(to.parse().expect("valid recipient"))
        .subject("Welcome aboard")
        .header(ContentType::TEXT_PLAIN)
        .body(format!("Hello {name}, your account is ready."))
        .expect("valid email");

    let mailer = SmtpTransport::builder_dangerous("127.0.0.1")
        .port(smtp_port)
        .build();

    mailer.send(&email)?;
    Ok(())
}
