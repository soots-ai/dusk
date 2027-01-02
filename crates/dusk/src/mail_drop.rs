//! The mail drop of the image: a mail server on loopback that accepts every mail. The identity
//! provider sends its mail there. With a mail server in the settings, the drop passes each mail
//! on to it, and without one it discards the mail. While `dusk invite` or `dusk recover` runs, that
//! command also gets a copy of each mail, over a connection of its own to the drop, and the mail
//! to the person it invites or recovers goes nowhere else.

use std::{
    io,
    path::Path,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::broadcast,
    time::sleep,
};

use crate::{config::Smtp, mail_relay};

/// Where it listens, as set in image/rauthy.toml.
pub const ADDRESS: &str = "127.0.0.1:8025";
/// The command that asks for a copy of each mail, followed by the day to day key and the address
/// whose next mail is not to be passed on.
pub const CATCH: &str = "XCATCH";
/// A line is read in pieces of this size at most, so that no line fills the memory.
const PIECE: u64 = 4096;
/// The most of one mail that is copied. The identity provider's mails are far smaller.
const MAIL_LIMIT: usize = 256 * 1024;
/// How long to wait before the next attempt.
const PAUSE: Duration = Duration::from_secs(1);

/// Who gets a copy of the mail that arrives now.
struct Shared {
    copies: broadcast::Sender<Arc<[u8]>>,
    /// The file with the key that asking for copies takes.
    key: PathBuf,
    /// Where mail goes on to.
    smtp: Option<Arc<Smtp>>,
    /// The addresses whose next mail a `dusk invite` or a `dusk recover` keeps to itself.
    held: Mutex<Vec<String>>,
}

impl Shared {
    fn held(&self) -> MutexGuard<'_, Vec<String>> {
        // Nothing can panic while it is held.
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes one hold of `address` away. `false`: there is none.
    fn release(&self, address: &str) -> bool {
        let mut held = self.held();
        let at = held
            .iter()
            .position(|held| held.eq_ignore_ascii_case(address));
        at.map(|at| held.swap_remove(at)).is_some()
    }

    /// A mail is complete: who wants it gets it.
    fn deliver(&self, recipients: Vec<String>, mail: Vec<u8>) {
        let mail: Arc<[u8]> = mail.into();
        // Nobody may be waiting for a copy.
        let _ = self.copies.send(Arc::clone(&mail));
        let Some(smtp) = &self.smtp else {
            return;
        };
        // The identity provider's own account has no mail box.
        let recipients: Vec<String> = recipients
            .into_iter()
            .filter(|to| !self.release(to) && !to.ends_with("@localhost"))
            .collect();
        if !recipients.is_empty() {
            tokio::spawn(mail_relay::send(Arc::clone(smtp), recipients, mail));
        }
    }
}

/// The address between the angle brackets of a `RCPT` command.
fn recipient(command: &[u8]) -> Option<String> {
    let command = std::str::from_utf8(command).ok()?;
    let (_, address) = command.split_once('<')?;
    let (address, _) = address.split_once('>')?;
    let plain = !address.is_empty() && !address.chars().any(char::is_control);
    plain.then(|| address.to_string())
}

/// Serves mail for as long as the server runs. `identity` is the identity provider's folder.
pub async fn run(identity: PathBuf, smtp: Option<Smtp>) {
    let drop = Arc::new(Shared {
        copies: broadcast::Sender::new(16),
        key: identity.join("keys/dusk"),
        smtp: smtp.map(Arc::new),
        held: Mutex::default(),
    });
    let mut reported = false;
    let listener = loop {
        match TcpListener::bind(ADDRESS).await {
            Ok(listener) => break listener,
            Err(error) => {
                if !reported {
                    tracing::warn!("the mail drop cannot listen on {ADDRESS}: {error}");
                    reported = true;
                }
                sleep(PAUSE).await;
            }
        }
    };
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                // A broken connection loses a mail that would be discarded anyway.
                tokio::spawn(session(stream, drop.clone()));
            }
            Err(_) => sleep(PAUSE).await,
        }
    }
}

/// One connection, with as much of SMTP as a sender needs. Nothing it sends is logged, and a
/// mail is kept only as long as it takes to copy it.
async fn session(stream: TcpStream, drop: Arc<Shared>) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    stream.write_all(b"220 localhost mail drop\r\n").await?;
    let mut piece = Vec::new();
    let mut mail: Option<Vec<u8>> = None;
    let mut recipients = Vec::new();
    let mut in_mail = false;
    let mut starts_line = true;
    loop {
        piece.clear();
        if (&mut stream)
            .take(PIECE)
            .read_until(b'\n', &mut piece)
            .await?
            == 0
        {
            return Ok(());
        }
        let first = starts_line;
        starts_line = piece.ends_with(b"\n");
        let end_of_mail = in_mail && first && (piece == b".\r\n" || piece == b".\n");
        // A mail over the limit is not copied at all.
        if let Some(mut copy) = mail.take() {
            if end_of_mail {
                mail = Some(copy);
            } else if copy.len() + piece.len() <= MAIL_LIMIT {
                copy.extend_from_slice(&piece);
                mail = Some(copy);
            }
        }
        // The rest of a long line is no command and no end of a mail.
        if !first {
            continue;
        }
        let reply: &[u8] = if in_mail {
            if !end_of_mail {
                continue;
            }
            in_mail = false;
            let recipients = std::mem::take(&mut recipients);
            if let Some(mail) = mail.take() {
                drop.deliver(recipients, mail);
            } else if drop.smtp.is_some() {
                tracing::warn!("a mail was too large to be sent");
            }
            b"250 taken\r\n"
        } else {
            let command = piece.get(..4).unwrap_or_default().to_ascii_uppercase();
            match command.as_slice() {
                b"EHLO" | b"HELO" | b"NOOP" => b"250 localhost\r\n",
                b"MAIL" | b"RSET" => {
                    recipients.clear();
                    b"250 localhost\r\n"
                }
                b"RCPT" => {
                    // The identity provider sends each mail to one person.
                    if recipients.len() < 10 {
                        recipients.extend(recipient(&piece));
                    }
                    b"250 localhost\r\n"
                }
                b"DATA" => {
                    in_mail = true;
                    let wanted = drop.copies.receiver_count() > 0 || drop.smtp.is_some();
                    mail = wanted.then(Vec::new);
                    b"354 end with a line that holds only a dot\r\n"
                }
                b"QUIT" => {
                    return stream.write_all(b"221 bye\r\n").await;
                }
                _ if piece.starts_with(CATCH.as_bytes()) => {
                    let given = String::from_utf8_lossy(&piece[CATCH.len()..]);
                    let mut words = given.split_whitespace();
                    if holds_key(words.next().unwrap_or_default().as_bytes(), &drop.key) {
                        let address = words.next().map(str::to_string);
                        drop.held().extend(address.clone());
                        let copied = copy(stream, drop.copies.subscribe()).await;
                        if let Some(address) = address {
                            drop.release(&address);
                        }
                        return copied;
                    }
                    b"535 not allowed\r\n"
                }
                _ => b"502 not supported\r\n",
            }
        };
        stream.write_all(reply).await?;
    }
}

fn holds_key(given: &[u8], file: &Path) -> bool {
    !given.is_empty() && std::fs::read(file).is_ok_and(|key| key.trim_ascii() == given)
}

/// Sends a copy of each further mail, as it came in and ended by its line with a dot, until the
/// other side closes the connection.
async fn copy(
    mut stream: BufReader<TcpStream>,
    mut mails: broadcast::Receiver<Arc<[u8]>>,
) -> io::Result<()> {
    stream.write_all(b"250 catching\r\n").await?;
    let mut unused = [0; 64];
    loop {
        tokio::select! {
            mail = mails.recv() => match mail {
                Ok(mail) => {
                    stream.write_all(&mail).await?;
                    stream.write_all(b".\r\n").await?;
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return Ok(()),
            },
            read = stream.read(&mut unused) => {
                if read? == 0 {
                    return Ok(());
                }
            }
        }
    }
}
