//! The mail drop of the image: a mail server on loopback that accepts every mail and discards
//! it. The identity provider sends its mail there.

use std::{io, time::Duration};

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::sleep,
};

/// Where it listens, as set in image/rauthy.toml.
const ADDRESS: &str = "127.0.0.1:8025";
/// A line is read in pieces of this size at most, so that no line fills the memory.
const PIECE: u64 = 4096;
/// How long to wait before the next attempt.
const PAUSE: Duration = Duration::from_secs(1);

/// Serves mail for as long as the server runs.
pub async fn run() {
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
                tokio::spawn(session(stream));
            }
            Err(_) => sleep(PAUSE).await,
        }
    }
}

/// One connection, with as much of SMTP as a sender needs. Nothing it sends is kept or logged.
async fn session(stream: TcpStream) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    stream.write_all(b"220 localhost mail drop\r\n").await?;
    let mut piece = Vec::new();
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
        // The rest of a long line is no command and no end of a mail.
        if !first {
            continue;
        }
        let reply: &[u8] = if in_mail {
            if piece != b".\r\n" && piece != b".\n" {
                continue;
            }
            in_mail = false;
            b"250 discarded\r\n"
        } else {
            let command = piece.get(..4).unwrap_or_default().to_ascii_uppercase();
            match command.as_slice() {
                b"EHLO" | b"HELO" | b"MAIL" | b"RCPT" | b"RSET" | b"NOOP" => b"250 localhost\r\n",
                b"DATA" => {
                    in_mail = true;
                    b"354 end with a line that holds only a dot\r\n"
                }
                b"QUIT" => {
                    return stream.write_all(b"221 bye\r\n").await;
                }
                _ => b"502 not supported\r\n",
            }
        };
        stream.write_all(reply).await?;
    }
}
