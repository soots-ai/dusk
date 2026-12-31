//! `dusk invite`, with stand-ins for PostgreSQL and the identity provider, so that it needs
//! neither of them on the machine.

use std::{
    collections::HashMap,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    process::{Child, Command},
    thread,
    time::{Duration, Instant, SystemTime},
};

const WAIT: Duration = Duration::from_secs(30);
const MAIL_DROP: &str = "127.0.0.1:8025";
const KEY: &str = "dusk$key-of-the-invite-test";

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Serves each connection in a thread of its own. A broken connection is the other side's.
fn stand_in(serve: fn(TcpStream) -> io::Result<()>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || serve(stream));
        }
    });
    address
}

/// The identity provider. The person of its one account did something on the set up page, so the
/// account is no longer new, but has no passkey.
fn identity_provider(stream: TcpStream) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut first = String::new();
    stream.read_line(&mut first)?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        stream.read_line(&mut line)?;
        if line.trim().is_empty() {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
    }
    stream.read_exact(&mut vec![0; length])?;

    let account = r#"{"id":"person1","email":"first@example.test","email_verified":true,"account_type":"password"}"#;
    let mut words = first.split_whitespace();
    let (status, body) = match (words.next().unwrap(), words.next().unwrap()) {
        ("GET", "/auth/v1/health") => (200, "{}"),
        ("POST", "/auth/v1/users") => {
            thread::spawn(mail_the_link);
            CREATED.set(()).unwrap();
            (200, account)
        }
        ("GET", "/auth/v1/users/email/first@example.test" | "/auth/v1/users/person1")
            if CREATED.get().is_some() =>
        {
            (200, account)
        }
        ("GET", "/auth/v1/users/person1/webauthn") => (200, "[]"),
        _ => (404, "{}"),
    };
    write!(
        stream.get_mut(),
        "HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Set once the account was made.
static CREATED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

fn mail_the_link() -> io::Result<()> {
    let mut stream = BufReader::new(TcpStream::connect(MAIL_DROP)?);
    let mut reply = String::new();
    stream.read_line(&mut reply)?;
    for line in [
        "HELO localhost",
        "MAIL FROM:<dusk@example.test>",
        "RCPT TO:<first@example.test>",
        "DATA",
        "\r\nhttps://dusk.example.test/auth/v1/users/person1/reset/token1\r\n.",
        "QUIT",
    ] {
        stream
            .get_mut()
            .write_all(format!("{line}\r\n").as_bytes())?;
        stream.read_line(&mut reply)?;
    }
    Ok(())
}

/// An empty PostgreSQL, as far as the wire: no statement finds a row, and a new invitation gives
/// back that it expires in 3 days.
fn database(mut stream: TcpStream) -> io::Result<()> {
    fn message(kind: u8, body: &[u8]) -> Vec<u8> {
        let length = u32::try_from(body.len() + 4).unwrap().to_be_bytes();
        [&[kind], &length[..], body].concat()
    }
    fn read_body(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
        let mut length = [0; 4];
        stream.read_exact(&mut length)?;
        let mut body = vec![0; u32::from_be_bytes(length) as usize - 4];
        stream.read_exact(&mut body)?;
        Ok(body)
    }
    fn text(body: &[u8], index: usize) -> String {
        let text = body.split(|byte| *byte == 0).nth(index).unwrap_or_default();
        String::from_utf8_lossy(text).into_owned()
    }
    let makes_invitation = |statement: &str| statement.contains("INSERT INTO invitation");

    // A request for TLS is declined; then comes the sign in.
    while read_body(&mut stream)?.starts_with(&80_877_103_u32.to_be_bytes()) {
        stream.write_all(b"N")?;
    }
    stream.write_all(&message(b'R', &[0; 4]))?;
    stream.write_all(&message(b'Z', b"I"))?;

    let mut statements = HashMap::new();
    let mut bound = String::new();
    let mut state = b'I';
    loop {
        let mut kind = [0];
        stream.read_exact(&mut kind)?;
        let body = read_body(&mut stream)?;
        let answer = match kind[0] {
            // A statement without parameters, such as BEGIN.
            b'Q' => {
                let begins = text(&body, 0).starts_with("BEGIN");
                state = if begins { b'T' } else { b'I' };
                [message(b'C', b"OK\0"), message(b'Z', &[state])].concat()
            }
            b'P' => {
                statements.insert(text(&body, 0), text(&body, 1));
                message(b'1', b"")
            }
            b'D' => {
                let statement = &statements[&text(&body[1..], 0)];
                let count = (1..10_u16)
                    .take_while(|n| statement.contains(&format!("${n}")))
                    .count();
                let mut parameters = u16::try_from(count).unwrap().to_be_bytes().to_vec();
                parameters.extend(25_u32.to_be_bytes().repeat(count));
                let columns = if makes_invitation(statement) {
                    // One column: no table, the type timestamptz with its size, in binary.
                    let mut column = b"\x00\x01expires_at\0\0\0\0\0\0\0".to_vec();
                    column.extend(1184_u32.to_be_bytes());
                    column.extend([0, 8, 255, 255, 255, 255, 0, 1]);
                    message(b'T', &column)
                } else {
                    message(b'n', b"")
                };
                [message(b't', &parameters), columns].concat()
            }
            b'B' => {
                bound = statements[&text(&body, 1)].clone();
                message(b'2', b"")
            }
            b'E' => {
                let mut rows = Vec::new();
                if makes_invitation(&bound) {
                    // In microseconds since 2000.
                    let start = SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800);
                    let expires = start.elapsed().unwrap() + Duration::from_secs(3 * 86_400);
                    let expires = u64::try_from(expires.as_micros()).unwrap().to_be_bytes();
                    rows = message(b'D', &[&[0, 1, 0, 0, 0, 8], &expires[..]].concat());
                }
                [rows, message(b'C', b"OK\0")].concat()
            }
            b'C' => message(b'3', b""),
            b'S' => message(b'Z', &[state]),
            b'X' => return Ok(()),
            _ => Vec::new(),
        };
        stream.write_all(&answer)?;
    }
}

/// Whether the mail drop is that of this test's server. Its port is fixed, so the server of
/// another test can have it first.
fn own_mail_drop() -> io::Result<bool> {
    let stream = TcpStream::connect(MAIL_DROP)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut stream = BufReader::new(stream);
    let mut reply = String::new();
    stream.read_line(&mut reply)?;
    write!(stream.get_mut(), "XCATCH {KEY}\r\n")?;
    reply.clear();
    stream.read_line(&mut reply)?;
    Ok(reply.starts_with("250"))
}

#[test]
fn an_account_without_a_passkey_does_not_end_the_wait() {
    let folder = tempfile::tempdir().unwrap();
    let identity = folder.path().join("identity");
    fs::create_dir_all(identity.join("keys")).unwrap();
    fs::write(identity.join("keys/dusk"), KEY).unwrap();
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = free.local_addr().unwrap().to_string();
    drop(free);
    let identity_provider = stand_in(identity_provider).to_string();
    let database = format!("postgres://dusk:dusk@{}/dusk", stand_in(database));
    let dusk = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_dusk"));
        command
            .args(["--listen", &listen, "--database", &database])
            .args(["--identity-provider", &identity_provider])
            .env("DUSK_DATA_DIR", folder.path())
            .env("DUSK_DEFAULT_LANGUAGE", "en")
            .env("DUSK_INVITE_WAIT_SECONDS", "4");
        command
    };
    let _server = Server(
        dusk()
            .arg("--bundled-identity")
            .arg(&identity)
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    while !own_mail_drop().unwrap_or(false) {
        assert!(start.elapsed() < WAIT, "waited too long for the mail drop");
        thread::sleep(Duration::from_millis(100));
    }

    let start = Instant::now();
    let invite = dusk()
        .args(["invite", "first@example.test"])
        .output()
        .unwrap();
    let waited = start.elapsed();
    let output = String::from_utf8_lossy(&invite.stdout);
    let message = String::from_utf8_lossy(&invite.stderr);
    // Without the link, it ended before it waited for the person.
    assert!(output.contains("/reset/token1"), "{output}{message}");
    assert_eq!(invite.status.code(), Some(1), "{output}{message}");
    assert!(
        message.contains("the person did not finish in time"),
        "{message}"
    );
    assert!(waited >= Duration::from_secs(4), "ended after {waited:?}");
}
