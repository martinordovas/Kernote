//! Outgoing email delivery for account confirmation links.
//!
//! Local development uses Mailpit (`compose.yaml`): plain SMTP on
//! `127.0.0.1:1025` with a web inbox on `http://127.0.0.1:8026`. The built-in
//! SMTP client intentionally supports only unauthenticated plain SMTP, which
//! is what Mailpit (and a local relay) exposes.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;

use crate::error::{AppError, AppResult};

const SMTP_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_PUBLIC_URL: &str = "http://localhost:4300";

/// Environment-driven SMTP settings. Defaults target the bundled Mailpit
/// service so `cargo run -p kernote-server` works out of the box after
/// `docker compose up -d mailpit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailConfig {
    pub smtp_host: String,
    pub smtp_port: u16,
    pub from: String,
    pub public_url: String,
}

impl MailConfig {
    pub fn from_env() -> Result<Self, String> {
        let smtp_host = std::env::var("KERNOTE_SMTP_HOST").unwrap_or_else(|_| "127.0.0.1".into());
        let smtp_port = match std::env::var("KERNOTE_SMTP_PORT") {
            Ok(raw) => raw
                .trim()
                .parse::<u16>()
                .map_err(|_| "KERNOTE_SMTP_PORT must be a valid port number".to_owned())?,
            Err(_) => 1025,
        };
        let from = std::env::var("KERNOTE_SMTP_FROM")
            .unwrap_or_else(|_| "Kernote <no-reply@kernote.local>".into());
        let public_url = std::env::var("KERNOTE_PUBLIC_URL")
            .unwrap_or_else(|_| DEFAULT_PUBLIC_URL.into())
            .trim()
            .trim_end_matches('/')
            .to_owned();
        if !(public_url.starts_with("http://") || public_url.starts_with("https://")) {
            return Err("KERNOTE_PUBLIC_URL must start with http:// or https://".into());
        }
        validate_header_value(&from, "KERNOTE_SMTP_FROM").map_err(|error| error.to_string())?;
        extract_address(&from).map_err(|error| error.to_string())?;
        Ok(Self {
            smtp_host,
            smtp_port,
            from,
            public_url,
        })
    }
}

/// A captured outgoing email (used by the in-memory mailer in tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentEmail {
    pub to: String,
    pub subject: String,
    pub body: String,
}

#[derive(Clone)]
enum Transport {
    Smtp {
        host: String,
        port: u16,
        from: String,
    },
    Disabled,
    Memory(Arc<Mutex<Vec<SentEmail>>>),
}

/// Mail delivery abstraction stored in `AppState`. Production uses the SMTP
/// transport, integration tests capture messages in memory, and `Disabled`
/// keeps registration usable without a mail server.
#[derive(Clone)]
pub struct Mailer {
    transport: Transport,
    public_url: Arc<str>,
}

impl Mailer {
    pub fn smtp(config: MailConfig) -> Self {
        Self {
            transport: Transport::Smtp {
                host: config.smtp_host,
                port: config.smtp_port,
                from: config.from,
            },
            public_url: Arc::from(config.public_url),
        }
    }

    pub fn disabled() -> Self {
        Self {
            transport: Transport::Disabled,
            public_url: Arc::from(DEFAULT_PUBLIC_URL),
        }
    }

    /// In-memory transport for tests. Clones share the same outbox.
    pub fn memory() -> Self {
        Self {
            transport: Transport::Memory(Arc::new(Mutex::new(Vec::new()))),
            public_url: Arc::from(DEFAULT_PUBLIC_URL),
        }
    }

    pub fn public_url(&self) -> &str {
        &self.public_url
    }

    /// Messages captured by the in-memory transport (empty for other modes).
    pub fn sent_messages(&self) -> Vec<SentEmail> {
        match &self.transport {
            Transport::Memory(outbox) => outbox
                .lock()
                .map(|messages| messages.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Send the account confirmation email with a single-use link.
    pub async fn send_verification(
        &self,
        to: &str,
        name: Option<&str>,
        token: &str,
        expires_hours: i64,
    ) -> AppResult<()> {
        // Token goes in the URL fragment: browsers never send fragments to
        // servers, so it stays out of Nginx/proxy access logs and Referer.
        let link = format!("{}/verify-email#token={token}", self.public_url);
        let greeting = match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => format!("Hi {name},"),
            None => "Hi,".to_owned(),
        };
        let subject = "Confirm your Kernote account";
        let body = format!(
            "{greeting}\n\nWelcome to Kernote! Please confirm your email address by opening this link:\n\n{link}\n\nThis link expires in {expires_hours} hours. If you did not create a Kernote account, you can ignore this email.\n"
        );
        self.send_email(to, subject, &body).await
    }

    async fn send_email(&self, to: &str, subject: &str, body: &str) -> AppResult<()> {
        validate_header_value(to, "recipient")?;
        validate_header_value(subject, "subject")?;
        match &self.transport {
            Transport::Disabled => Ok(()),
            Transport::Memory(outbox) => {
                let mut messages = outbox
                    .lock()
                    .map_err(|_| AppError::EmailDelivery("email outbox lock poisoned".into()))?;
                messages.push(SentEmail {
                    to: to.to_owned(),
                    subject: subject.to_owned(),
                    body: body.to_owned(),
                });
                Ok(())
            }
            Transport::Smtp { host, port, from } => {
                let envelope_from = extract_address(from)?;
                let recipient = extract_address(to)?;
                let message = build_message(from, to, subject, body, Utc::now())?;
                tokio::time::timeout(
                    SMTP_TIMEOUT,
                    smtp_send(host, *port, &envelope_from, &recipient, &message),
                )
                .await
                .map_err(|_| AppError::EmailDelivery("SMTP delivery timed out".into()))?
            }
        }
    }
}

fn validate_header_value(value: &str, field: &str) -> Result<(), AppError> {
    if value.trim().is_empty() {
        return Err(AppError::EmailDelivery(format!(
            "email {field} cannot be empty"
        )));
    }
    if value.contains(['\r', '\n']) {
        return Err(AppError::EmailDelivery(format!(
            "email {field} cannot contain line breaks"
        )));
    }
    Ok(())
}

/// Accept both `"Name <address@domain>"` and a bare address.
fn extract_address(raw: &str) -> AppResult<String> {
    validate_header_value(raw, "address")?;
    let trimmed = raw.trim();
    let address = match (trimmed.rfind('<'), trimmed.rfind('>')) {
        (Some(start), Some(end)) if end > start + 1 => trimmed[start + 1..end].trim(),
        (Some(_), Some(_)) => {
            return Err(AppError::EmailDelivery(format!(
                "invalid email address: {raw}"
            )))
        }
        _ => trimmed,
    };
    if !address.contains('@')
        || address.chars().any(char::is_whitespace)
        || address.len() > 254
        || address.contains(['<', '>'])
    {
        return Err(AppError::EmailDelivery(format!(
            "invalid email address: {raw}"
        )));
    }
    Ok(address.to_owned())
}

fn build_message(
    from: &str,
    to: &str,
    subject: &str,
    body: &str,
    now: DateTime<Utc>,
) -> AppResult<String> {
    validate_header_value(from, "from")?;
    validate_header_value(to, "recipient")?;
    validate_header_value(subject, "subject")?;
    let domain = extract_address(from)
        .ok()
        .and_then(|address| address.split_once('@').map(|(_, domain)| domain.to_owned()))
        .filter(|domain| !domain.is_empty())
        .unwrap_or_else(|| "kernote.local".into());
    let message_id = format!("<{}@{}>", uuid::Uuid::new_v4().simple(), domain);
    let mut message = String::new();
    message.push_str(&format!("From: {from}\r\n"));
    message.push_str(&format!("To: {to}\r\n"));
    message.push_str(&format!("Subject: {subject}\r\n"));
    message.push_str(&format!("Date: {}\r\n", now.to_rfc2822()));
    message.push_str(&format!("Message-ID: {message_id}\r\n"));
    message.push_str("MIME-Version: 1.0\r\n");
    message.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    message.push_str("Content-Transfer-Encoding: 8bit\r\n");
    message.push_str("\r\n");
    let normalized = body.replace("\r\n", "\n").replace('\r', "\n");
    for line in normalized.lines() {
        if line.starts_with('.') {
            message.push('.');
        }
        message.push_str(line);
        message.push_str("\r\n");
    }
    Ok(message)
}

fn smtp_io(error: std::io::Error) -> AppError {
    AppError::EmailDelivery(format!("SMTP I/O error: {error}"))
}

fn smtp_protocol(message: impl Into<String>) -> AppError {
    AppError::EmailDelivery(message.into())
}

async fn send_command(writer: &mut OwnedWriteHalf, command: &str) -> AppResult<()> {
    writer
        .write_all(command.as_bytes())
        .await
        .map_err(smtp_io)?;
    writer.write_all(b"\r\n").await.map_err(smtp_io)?;
    writer.flush().await.map_err(smtp_io)
}

async fn read_response(reader: &mut BufReader<OwnedReadHalf>) -> AppResult<(u16, String)> {
    let mut full = String::new();
    loop {
        let mut line = String::new();
        let read = tokio::time::timeout(SMTP_TIMEOUT, reader.read_line(&mut line))
            .await
            .map_err(|_| AppError::EmailDelivery("SMTP response timed out".into()))?
            .map_err(smtp_io)?;
        if read == 0 {
            return Err(smtp_protocol("SMTP connection closed unexpectedly"));
        }
        full.push_str(&line);
        let bytes = line.as_bytes();
        // Multiline replies use `250-...` continuation lines and end with
        // `250 ...` (or a bare `250`).
        if bytes.len() < 4 || bytes[3] != b'-' {
            let code = line
                .get(0..3)
                .and_then(|value| value.parse::<u16>().ok())
                .ok_or_else(|| smtp_protocol(format!("invalid SMTP response: {}", line.trim())))?;
            return Ok((code, full));
        }
    }
}

async fn expect_response(
    reader: &mut BufReader<OwnedReadHalf>,
    expected: &[u16],
    stage: &str,
) -> AppResult<()> {
    let (code, response) = read_response(reader).await?;
    if expected.contains(&code) {
        Ok(())
    } else {
        Err(smtp_protocol(format!(
            "SMTP {stage} failed with {code}: {}",
            response.trim()
        )))
    }
}

async fn smtp_send(host: &str, port: u16, from: &str, to: &str, message: &str) -> AppResult<()> {
    let stream = TcpStream::connect((host, port)).await.map_err(|error| {
        AppError::EmailDelivery(format!(
            "cannot connect to SMTP server {host}:{port}: {error}"
        ))
    })?;
    let (read_half, mut writer) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    expect_response(&mut reader, &[220], "greeting").await?;
    send_command(&mut writer, "EHLO localhost").await?;
    let (code, _) = read_response(&mut reader).await?;
    if !(200..300).contains(&code) {
        send_command(&mut writer, "HELO localhost").await?;
        expect_response(&mut reader, &[250], "HELO").await?;
    }
    send_command(&mut writer, &format!("MAIL FROM:<{from}>")).await?;
    expect_response(&mut reader, &[250], "MAIL FROM").await?;
    send_command(&mut writer, &format!("RCPT TO:<{to}>")).await?;
    expect_response(&mut reader, &[250, 251], "RCPT TO").await?;
    send_command(&mut writer, "DATA").await?;
    expect_response(&mut reader, &[354], "DATA").await?;
    writer
        .write_all(message.as_bytes())
        .await
        .map_err(smtp_io)?;
    writer.write_all(b".\r\n").await.map_err(smtp_io)?;
    writer.flush().await.map_err(smtp_io)?;
    expect_response(&mut reader, &[250], "message body").await?;
    let _ = send_command(&mut writer, "QUIT").await;
    let _ = read_response(&mut reader).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_dot_stuffs_body_lines() {
        let message = build_message(
            "Kernote <no-reply@kernote.local>",
            "user@example.com",
            "Confirm your Kernote account",
            "First line\n.hidden\nLast line",
            DateTime::from_timestamp(0, 0).unwrap(),
        )
        .unwrap();
        assert!(message.contains("From: Kernote <no-reply@kernote.local>\r\n"));
        assert!(message.contains("To: user@example.com\r\n"));
        assert!(message.contains("Subject: Confirm your Kernote account\r\n"));
        assert!(message.contains("\r\n\r\nFirst line\r\n..hidden\r\nLast line\r\n"));
    }

    #[test]
    fn extracts_bare_and_angle_addresses() {
        assert_eq!(
            extract_address("Kernote <no-reply@kernote.local>").unwrap(),
            "no-reply@kernote.local"
        );
        assert_eq!(
            extract_address(" user@example.com ").unwrap(),
            "user@example.com"
        );
        assert!(extract_address("not-an-address").is_err());
        assert!(extract_address("bad\r\nBcc: x@y.z").is_err());
    }

    #[tokio::test]
    async fn smtp_transport_delivers_verification_email() {
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read_half, mut writer) = stream.into_split();
            let mut reader = BufReader::new(read_half);
            writer.write_all(b"220 test ESMTP\r\n").await.unwrap();
            let mut transcript = String::new();
            let mut in_data = false;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).await.unwrap() == 0 {
                    break;
                }
                transcript.push_str(&line);
                if in_data {
                    if line == ".\r\n" {
                        in_data = false;
                        writer.write_all(b"250 queued\r\n").await.unwrap();
                    }
                    continue;
                }
                if line.starts_with("EHLO") || line.starts_with("HELO") {
                    writer
                        .write_all(b"250-test\r\n250 SIZE 1048576\r\n")
                        .await
                        .unwrap();
                } else if line.starts_with("MAIL FROM") || line.starts_with("RCPT TO") {
                    writer.write_all(b"250 ok\r\n").await.unwrap();
                } else if line.starts_with("DATA") {
                    in_data = true;
                    writer.write_all(b"354 go ahead\r\n").await.unwrap();
                } else if line.starts_with("QUIT") {
                    writer.write_all(b"221 bye\r\n").await.unwrap();
                    break;
                }
            }
            transcript
        });

        let mailer = Mailer::smtp(MailConfig {
            smtp_host: "127.0.0.1".into(),
            smtp_port: port,
            from: "Kernote <no-reply@kernote.local>".into(),
            public_url: "http://localhost:4300".into(),
        });
        mailer
            .send_verification("user@example.com", Some("Ada"), "abc123", 24)
            .await
            .unwrap();

        let transcript = server.await.unwrap();
        assert!(transcript.contains("EHLO localhost\r\n"));
        assert!(transcript.contains("MAIL FROM:<no-reply@kernote.local>\r\n"));
        assert!(transcript.contains("RCPT TO:<user@example.com>\r\n"));
        assert!(transcript.contains("Subject: Confirm your Kernote account\r\n"));
        assert!(transcript.contains("Hi Ada,"));
        assert!(transcript.contains("http://localhost:4300/verify-email#token=abc123"));
        assert!(!transcript.contains("verify-email?token="));
    }
}
