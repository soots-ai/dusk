//! The mail drop of the image: a mail server on loopback that accepts every mail and discards
//! it. The identity provider sends its mail there. While `dusk invite` runs, it also gets a copy
//! of each mail, over a connection of its own to the drop.

use std::{io, path::Path, path::PathBuf, sync::Arc, time::Duration};

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::broadcast,
    time::sleep,
};

/// Where it listens, as set in image/rauthy.toml.
pub const ADDRESS: &str = "127.0.0.1:8025";
/// The command that asks for a copy of each mail, followed by the day to day key.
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
}

/// Serves mail for as long as the server runs. `identity` is the identity provider's folder.
pub async fn run(identity: PathBuf) {
    let drop = Arc::new(Shared {
        copies: broadcast::Sender::new(16),
        key: identity.join("keys/dusk"),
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
            if let Some(mail) = mail.take() {
                // Nobody may be waiting for it any more.
                let _ = drop.copies.send(mail.into());
            }
            b"250 discarded\r\n"
        } else {
            let command = piece.get(..4).unwrap_or_default().to_ascii_uppercase();
            match command.as_slice() {
                b"EHLO" | b"HELO" | b"MAIL" | b"RCPT" | b"RSET" | b"NOOP" => b"250 localhost\r\n",
                b"DATA" => {
                    in_mail = true;
                    mail = (drop.copies.receiver_count() > 0).then(Vec::new);
                    b"354 end with a line that holds only a dot\r\n"
                }
                b"QUIT" => {
                    return stream.write_all(b"221 bye\r\n").await;
                }
                _ if piece.starts_with(CATCH.as_bytes()) => {
                    if holds_key(&piece[CATCH.len()..], &drop.key) {
                        return copy(stream, drop.copies.subscribe()).await;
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
    let given = given.trim_ascii();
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
