//! Passes a mail that the identity provider gave the mail drop on to the mail server of the
//! settings. Nothing of a mail, no address and no password is logged: a mail can hold a link.

use std::{sync::Arc, time::Duration};

use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::{sleep, timeout},
};
use tokio_rustls::{
    rustls::{
        self,
        pki_types::{pem::PemObject, CertificateDer, ServerName},
        ClientConfig, RootCertStore,
    },
    TlsConnector,
};

use crate::config::{Smtp, SmtpSecurity};

/// The certificate authorities of the system.
const AUTHORITIES: &str = "/etc/ssl/certs/ca-certificates.crt";
/// How long one attempt may take.
const LIMIT: Duration = Duration::from_secs(60);
/// How long to wait before each further attempt.
const PAUSES: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(30)];
/// Far more than a reply of a mail server needs.
const REPLY_LIMIT: u64 = 16 * 1024;

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<S: AsyncRead + AsyncWrite + Unpin + Send> Stream for S {}

/// Sends `mail`, as it came in over SMTP without its line with a dot, to `recipients`, and tries
/// again when that fails.
pub async fn send(smtp: Arc<Smtp>, recipients: Vec<String>, mail: Arc<[u8]>) {
    let mut pauses = PAUSES.iter();
    loop {
        let attempt = timeout(LIMIT, attempt(&smtp, &recipients, &mail)).await;
        let Err(failure) = attempt.unwrap_or_else(|_| Err("it took too long".into())) else {
            return;
        };
        let Some(pause) = pauses.next() else {
            tracing::warn!("a mail could not be sent: {failure}");
            return;
        };
        sleep(*pause).await;
    }
}

async fn attempt(smtp: &Smtp, recipients: &[String], mail: &[u8]) -> Result<(), String> {
    let stream = TcpStream::connect((smtp.host.as_str(), smtp.port))
        .await
        .map_err(|_| "the mail server does not answer")?;
    let mut server = match smtp.security {
        SmtpSecurity::Tls => Server::new(encrypted(&smtp.host, stream).await?),
        SmtpSecurity::StartTls | SmtpSecurity::None => Server::new(Box::new(stream)),
    };
    server.expect("its greeting", &[220]).await?;
    // The address of this connection, as a name: the server knows it anyway.
    let hello = "EHLO [127.0.0.1]";
    let mut offered = server.command(hello, "the greeting", &[250]).await?;
    if smtp.security == SmtpSecurity::StartTls {
        // Without encryption nothing is sent.
        server.command("STARTTLS", "STARTTLS", &[220]).await?;
        // What came before the encryption is not read as if it came through it.
        if !server.0.buffer().is_empty() {
            return Err("the mail server sent more than its answer to STARTTLS".into());
        }
        server = Server::new(encrypted(&smtp.host, server.0.into_inner()).await?);
        offered = server.command(hello, "the greeting", &[250]).await?;
    }
    if let Some((user, password)) = &smtp.sign_in {
        sign_in(&mut server, &offered, user, password).await?;
    }
    let from = format!("MAIL FROM:<{}>", smtp.from_address);
    server.command(&from, "the sender", &[250]).await?;
    for recipient in recipients {
        let to = format!("RCPT TO:<{recipient}>");
        server.command(&to, "a recipient", &[250, 251]).await?;
    }
    server.command("DATA", "the mail", &[354]).await?;
    server.write(mail).await?;
    server.command(".", "the mail", &[250]).await?;
    // The mail is sent; how the goodbye goes does not change that.
    let _ = server.command("QUIT", "the goodbye", &[221]).await;
    Ok(())
}

/// Signs in with `PLAIN`, or with `LOGIN` when the server offers only that.
async fn sign_in(
    server: &mut Server,
    offered: &[String],
    user: &str,
    password: &str,
) -> Result<(), String> {
    let mechanisms: Vec<String> = offered
        .iter()
        .filter_map(|line| {
            line.to_ascii_uppercase()
                .strip_prefix("AUTH")
                .map(String::from)
        })
        .collect();
    let offers = |name: &str| {
        mechanisms
            .iter()
            .any(|line| line.split([' ', '=']).any(|offered| offered == name))
    };
    if offers("LOGIN") && !offers("PLAIN") {
        let what = "the user name and password";
        server.command("AUTH LOGIN", what, &[334]).await?;
        server
            .command(&base64(user.as_bytes()), what, &[334])
            .await?;
        server
            .command(&base64(password.as_bytes()), what, &[235])
            .await?;
    } else {
        let plain = base64(format!("\0{user}\0{password}").as_bytes());
        let command = format!("AUTH PLAIN {plain}");
        server
            .command(&command, "the user name and password", &[235])
            .await?;
    }
    Ok(())
}

/// `stream` encrypted, once the server has shown a certificate for `host`.
async fn encrypted(host: &str, stream: impl Stream + 'static) -> Result<Box<dyn Stream>, String> {
    let mut authorities = RootCertStore::empty();
    let certificates = CertificateDer::pem_file_iter(AUTHORITIES)
        .map_err(|_| "the certificate authorities of the system cannot be read")?;
    authorities.add_parsable_certificates(certificates.flatten());
    // The one provider that the lock file holds.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| "encryption cannot be set up")?
        .with_root_certificates(authorities)
        .with_no_client_auth();
    let name =
        ServerName::try_from(host.to_string()).map_err(|_| "DUSK_SMTP_HOST is not a host name")?;
    let stream = TlsConnector::from(Arc::new(config))
        .connect(name, stream)
        .await
        .map_err(|_| "no encrypted connection with the mail server")?;
    Ok(Box::new(stream))
}

/// The connection with the mail server.
struct Server(BufReader<Box<dyn Stream>>);

impl Server {
    fn new(stream: Box<dyn Stream>) -> Self {
        Self(BufReader::new(stream))
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let stream = self.0.get_mut();
        let written = async {
            stream.write_all(bytes).await?;
            stream.flush().await
        };
        written
            .await
            .map_err(|_| "the connection with the mail server broke".into())
    }

    async fn command(
        &mut self,
        line: &str,
        what: &str,
        expected: &[u16],
    ) -> Result<Vec<String>, String> {
        self.write(format!("{line}\r\n").as_bytes()).await?;
        self.expect(what, expected).await
    }

    /// The texts of the next reply, when its code is one of `expected`. The failure names the
    /// code alone: a server's words can repeat an address.
    async fn expect(&mut self, what: &str, expected: &[u16]) -> Result<Vec<String>, String> {
        let broken = || "the mail server gave no answer".to_string();
        let mut reply = (&mut self.0).take(REPLY_LIMIT);
        let mut texts = Vec::new();
        loop {
            let mut line = Vec::new();
            reply
                .read_until(b'\n', &mut line)
                .await
                .map_err(|_| broken())?;
            if !line.ends_with(b"\n") {
                return Err(broken());
            }
            let line = String::from_utf8_lossy(&line);
            let code: u16 = line
                .get(..3)
                .and_then(|code| code.parse().ok())
                .ok_or_else(broken)?;
            texts.push(line.get(4..).unwrap_or_default().trim_end().to_string());
            // A `-` after the code says that more lines follow.
            if line.as_bytes().get(3) != Some(&b'-') {
                return match expected.contains(&code) {
                    true => Ok(texts),
                    false => Err(format!("the mail server answered {code} to {what}")),
                };
            }
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let value = (0..3).fold(0, |value, at| {
            (value << 8) | u32::from(group.get(at).copied().unwrap_or(0))
        });
        for at in 0..4 {
            text.push(match at <= group.len() {
                true => char::from(DIGITS[(value >> (18 - 6 * at)) as usize & 63]),
                false => '=',
            });
        }
    }
    text
}
